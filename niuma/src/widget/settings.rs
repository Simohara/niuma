//! Settings draft, text editing, validation and prototype geometry.

use super::eggs::pop;
use super::tour::DIM;
use super::{
    GREEN, INK, Key, List, MUTED, Now, PANEL, Pose, RIGHT, TITLE_HEIGHT, View, WHITE, Widget, ease, fade, mix, tinted,
    whole_second,
};
use crate::salary::{self, Calendar, Settings, WorkState};
use crate::scene::{Align, Color, Field, Font, Icon, Id, Image, Kind, Rect, TextMeasure, Toggle};
use crate::strings::{LANGUAGE_NAMES, Language};

const ROW_TOP: f32 = TITLE_HEIGHT + 4.0;
const ROW_HEIGHT: f32 = 44.0;
const CONTROL_X: f32 = 20.0 + 72.0;
const ROW_DURATION: f64 = 0.35;
const ROW_DELAY: f64 = 0.1;
const ROW_STAGGER: f64 = 0.04;
const HOVER_DURATION: f64 = 0.15;
const ERROR: Color = Color::hex(0xB93832, 1.0);
/// The plain page, as picked on `spike/proto-overtime` (layout B): nine rows of this height. In order:
/// salary, pay days, hours, lunch, workdays, wish, calendar, language, and the two switches on one row.
/// The first-run guide keeps its eight rows of `ROW_HEIGHT` and shows neither calendar nor language (R52).
const PLAIN_HEIGHT: f32 = 39.0;
/// Where each row sits on the plain page, by row number.
const PLAIN_SLOT: [usize; 10] = [0, 1, 2, 3, 4, 8, 5, 8, 6, 7];
const CALENDARS: [(Calendar, &str); 3] = [
    (Calendar::CN, "cal.cn"),
    (Calendar::JP, "cal.jp"),
    (Calendar::None, "cal.none"),
];
const LANGUAGES: [Language; 3] = [Language::Zh, Language::Ja, Language::En];
const LABELS: [&str; 10] = [
    "set.salary",
    "set.paydays",
    "set.hours",
    "set.lunch",
    "set.workdays",
    "set.altweeks",
    "set.wish",
    "set.autostart",
    "set.calendar",
    "set.language",
];
const TOGGLES: [Toggle; 3] = [Toggle::Lunch, Toggle::AlternateWeeks, Toggle::AutoStart];
const FIELDS: [Field; 9] = [
    Field::MonthlySalary,
    Field::PayDays,
    Field::AttendedDays,
    Field::WorkStart,
    Field::WorkEnd,
    Field::LunchStart,
    Field::LunchEnd,
    Field::GoalName,
    Field::GoalAmount,
];

// The first-run guide on this page (ticket 21, the prototype's `SETUP`, layout A). Four steps of two
// rows each. The lit step gets a heading above it and a live preview below; the other rows make room,
// dim, and the page moves up a row with every step.
const HEADS: [&str; 4] = ["guide.1", "guide.2", "guide.3", "guide.4"];
const STEP_HEAD: f32 = 34.0;
const STEP_PREVIEW: f32 = 68.0;
/// The rows move for this long on power3.inOut.
const STEP_TIME: f64 = 0.45;
/// The old heading and preview fade out over `.0` on power1.in; the new ones start at `.1` and take
/// `.2` on power2.out.
const STEP_FADE: (f64, f64, f64) = (0.15, 0.27, 0.25);
/// A preview's numbers follow an edit for this long on power2.out; the wish's bar takes `SLIDE_FILL`.
const SLIDE: f64 = 0.35;
const SLIDE_FILL: f64 = 0.6;
/// Rows that would stick out from under the buttons are not shown: the page's rows end here.
const ROWS_END: f32 = 360.0;
const BROWN: Color = Color::hex(0x8A5A2B, 1.0);
// What the previews show, as indices into `Page::slides`.
const RATE: usize = 0;
const MONTH: usize = 1;
const WORK: usize = 2;
const LUNCH: usize = 4;
const FILL: usize = 6;
const WEEKS: usize = 7;

#[derive(Clone, Copy)]
struct Steps {
    step: usize,
    from: usize,
    since: f64,
}

/// One number of a preview on its way to a new value.
#[derive(Clone, Copy)]
struct Slide {
    from: f64,
    to: f64,
    start: f64,
}

/// The row an element of the page belongs to: 0–7 as the guide knows them, 8 the calendar, 9 the language.
fn row_of(id: Id) -> Option<usize> {
    Some(match id {
        Id::SettingsRow(row) => usize::from(row),
        Id::Field(Field::MonthlySalary) => 0,
        Id::Field(Field::PayDays | Field::AttendedDays) => 1,
        Id::Field(Field::WorkStart | Field::WorkEnd) => 2,
        Id::Field(Field::LunchStart | Field::LunchEnd) | Id::Toggle(Toggle::Lunch) => 3,
        Id::WeekdayChip(_) => 4,
        Id::Toggle(Toggle::AlternateWeeks) => 5,
        Id::Field(Field::GoalName | Field::GoalAmount) => 6,
        Id::Toggle(Toggle::AutoStart) => 7,
        Id::CalendarChip(_) => 8,
        Id::LanguageChip(_) => 9,
        _ => return None,
    })
}

/// How far `row` sits from its plain place at `step`: below the heading, below the preview, and a row
/// further up with every step. The buttons (row 8) stay.
fn shift_at(step: usize, row: usize) -> f32 {
    if row >= 8 {
        return 0.0;
    }
    let head = if row >= 2 * step { STEP_HEAD } else { 0.0 };
    let preview = if row > 2 * step + 1 { STEP_PREVIEW } else { 0.0 };
    head + preview - ROW_HEIGHT * step as f32
}

fn alpha_at(step: usize, row: usize) -> f32 {
    let top = 4.0 + ROW_HEIGHT * row as f32 + shift_at(step, row);
    if top + ROW_HEIGHT > ROWS_END {
        0.0
    } else if row / 2 == step {
        1.0
    } else {
        DIM
    }
}

/// The wish's name is the user's own text and may hold any character; every other field holds a number or a time.
fn font(field: Field) -> Font {
    if field == Field::GoalName {
        Font::Typed
    } else {
        Font::Mono
    }
}

fn index(field: Field) -> usize {
    FIELDS.iter().position(|&f| f == field).unwrap_or(0)
}

/// Marks `field` as wrong. A field keeps its first reason.
fn reject(invalid: &mut [Option<&'static str>; 9], field: Field, why: &'static str) {
    invalid[index(field)].get_or_insert(why);
}

fn suffix(language: Language, field: Field) -> &'static str {
    match field {
        Field::MonthlySalary | Field::GoalAmount => language.text("unit.yuan"),
        Field::PayDays => language.text("unit.days_month"),
        Field::AttendedDays => language.text("unit.days"),
        _ => "",
    }
}

fn text_box(language: Language, field: Field, rect: Rect, measure: &dyn TextMeasure) -> Rect {
    let suffix = suffix(language, field);
    let width = if suffix.is_empty() {
        0.0
    } else {
        measure.width(suffix, Font::Ui, 12.0, 400) + 4.0
    };
    Rect::new(
        rect.x + 11.0,
        rect.y + 1.0,
        (rect.w - 22.0 - width).max(0.0),
        rect.h - 2.0,
    )
}

fn time(text: &str) -> Option<i32> {
    let (hour, minute) = text.trim().split_once(':')?;
    if hour.is_empty()
        || hour.len() > 2
        || minute.len() != 2
        || !hour.bytes().chain(minute.bytes()).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let (hour, minute) = (hour.parse::<i32>().ok()?, minute.parse::<i32>().ok()?);
    (hour < 24 && minute < 60).then(|| salary::hm(hour, minute))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Hover {
    start: f64,
    from: f32,
    on: bool,
}

impl Hover {
    fn at(self, mono: f64) -> f32 {
        let e = ease("power1.out").at(((mono - self.start) / HOVER_DURATION).clamp(0.0, 1.0)) as f32;
        mix(self.from, f32::from(self.on), e)
    }
    fn set(&mut self, on: bool, mono: f64) {
        if self.on != on {
            *self = Self {
                start: mono,
                from: self.at(mono),
                on,
            };
        }
    }
    fn moving(self, mono: f64) -> bool {
        mono < self.start + HOVER_DURATION && self.from != f32::from(self.on)
    }
}

pub(super) struct Page {
    draft: Settings,
    entered: f64,
    knobs: [Hover; 3],
    values: [String; 9],
    /// Why each field was rejected at the last save. The page shows the first reason beside the buttons.
    invalid: [Option<&'static str>; 9],
    focus: Option<Field>,
    cursor: usize,
    selected: bool,
    /// The first-run guide's step; None on the plain page.
    steps: Option<Steps>,
    /// What the guide's previews show, each on its way to what the fields say now.
    slides: [Slide; 8],
    /// Paid hours of the day as the fields have it, and the working days the wish takes; 0 = unknown.
    hours: f64,
    days_to: f64,
}

impl Page {
    pub(super) fn new(draft: Settings, entered: f64) -> Self {
        let knobs = [draft.lunch_enabled, draft.alternate_weeks, draft.auto_start].map(|on| Hover {
            start: f64::NEG_INFINITY,
            from: f32::from(on),
            on,
        });
        let values = [
            draft.monthly_salary.to_string(),
            draft.pay_days_per_month.to_string(),
            draft.attended_days.to_string(),
            super::panel::clock_text(draft.work_start),
            super::panel::clock_text(draft.work_end),
            super::panel::clock_text(draft.lunch_start),
            super::panel::clock_text(draft.lunch_end),
            draft.goal_name.clone(),
            draft.goal_amount.to_string(),
        ];
        Self {
            draft,
            entered,
            knobs,
            values,
            invalid: [None; 9],
            focus: None,
            cursor: 0,
            selected: false,
            steps: None,
            slides: [Slide {
                from: 0.0,
                to: 0.0,
                start: f64::NEG_INFINITY,
            }; 8],
            hours: 0.0,
            days_to: 0.0,
        }
    }
    /// Turns the page into the first-run guide's, at its first step.
    pub(super) fn guide(&mut self, now: Now) {
        self.steps = Some(Steps {
            step: 0,
            from: 0,
            since: f64::NEG_INFINITY,
        });
        self.focus_on(Field::MonthlySalary);
        self.retarget(now);
        for slide in &mut self.slides {
            slide.start = f64::NEG_INFINITY;
        }
    }
    /// Lights the next step and puts the caret in its first field.
    fn next(&mut self, mono: f64) {
        let Some(steps) = &mut self.steps else { return };
        *steps = Steps {
            step: steps.step + 1,
            from: steps.step,
            since: mono,
        };
        match steps.step {
            1 => self.focus_on(Field::WorkStart),
            3 => self.focus_on(Field::GoalName),
            _ => self.focus = None,
        }
    }
    /// The row takes clicks and keys: any row of the plain page, the lit step's of the guide.
    /// How far below the first row's top `row` starts, and how tall it is.
    fn place(&self, row: usize) -> (f32, f32) {
        if self.steps.is_some() {
            (ROW_HEIGHT * row as f32, ROW_HEIGHT)
        } else {
            (PLAIN_HEIGHT * PLAIN_SLOT[row] as f32, PLAIN_HEIGHT)
        }
    }
    fn lit(&self, row: usize) -> bool {
        self.steps.is_none_or(|steps| row / 2 == steps.step)
    }
    fn step_ease(&self, mono: f64) -> f32 {
        self.steps.map_or(1.0, |steps| {
            ease("power3.inOut").at(((mono - steps.since) / STEP_TIME).clamp(0.0, 1.0)) as f32
        })
    }
    fn row_alpha(&self, row: usize, mono: f64) -> f32 {
        self.steps.map_or(1.0, |steps| {
            mix(
                alpha_at(steps.from, row),
                alpha_at(steps.step, row),
                self.step_ease(mono),
            )
        })
    }
    /// What the previews should show for the fields as they are: see the indices above.
    fn targets(&mut self, now: Now) -> [f64; 8] {
        let number = |field| {
            self.values[index(field)]
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        let mut probe = self.draft.clone();
        for (field, target) in [
            (Field::WorkStart, &mut probe.work_start),
            (Field::WorkEnd, &mut probe.work_end),
            (Field::LunchStart, &mut probe.lunch_start),
            (Field::LunchEnd, &mut probe.lunch_end),
        ] {
            *target = time(&self.values[index(field)]).unwrap_or(-1);
        }
        // The schedule alone first, as `validate` asks it; then with the pay.
        (probe.monthly_salary, probe.pay_days_per_month) = (1.0, 1.0);
        let schedule = salary::compute(&probe, now.wall);
        probe.monthly_salary = number(Field::MonthlySalary).unwrap_or(0.0);
        probe.pay_days_per_month = number(Field::PayDays).unwrap_or(0.0);
        let paid = salary::compute(&probe, now.wall);
        let daily = paid.hourly_rate * paid.total_hours;
        let mut to = self.slides.map(|slide| slide.to);
        to[RATE] = paid.hourly_rate / 3600.0;
        to[MONTH] = number(Field::AttendedDays).unwrap_or(0.0) * daily;
        self.hours = schedule.total_hours;
        if schedule.total_hours > 0.0 {
            // The day as a strip 320 wide. Without a lunch the gap closes in the middle of the day.
            let x = |secs: i32| f64::from(secs) / 86400.0 * 320.0;
            let (start, end) = (x(probe.work_start), x(probe.work_end));
            let lunch = schedule.total_hours * 3600.0 < f64::from(probe.work_end - probe.work_start) - 0.5;
            let middle = (start + end) / 2.0;
            (to[WORK], to[WORK + 1]) = (start, end);
            (to[LUNCH], to[LUNCH + 1]) = if lunch {
                (x(probe.lunch_start), x(probe.lunch_end))
            } else {
                (middle, middle)
            };
        }
        let price = number(Field::GoalAmount).unwrap_or(0.0);
        let wish = !self.values[index(Field::GoalName)].trim().is_empty() && price > 0.0 && daily > 0.0;
        self.days_to = if wish { (price / daily).ceil() } else { 0.0 };
        to[FILL] = if wish { (daily / price).min(1.0) } else { 0.0 };
        to[WEEKS] = f64::from(u8::from(self.draft.alternate_weeks && !self.draft.work_days[6]));
        to
    }
    /// After any edit: every preview number that changed starts towards its new value.
    pub(super) fn retarget(&mut self, now: Now) {
        if self.steps.is_none() {
            return;
        }
        let to = self.targets(now);
        for (i, to) in to.into_iter().enumerate() {
            if to != self.slides[i].to {
                self.slides[i] = Slide {
                    from: self.slide(i, now.mono),
                    to,
                    start: now.mono,
                };
            }
        }
    }
    fn slide(&self, i: usize, mono: f64) -> f64 {
        let Slide { from, to, start } = self.slides[i];
        let length = if i == FILL && to > from { SLIDE_FILL } else { SLIDE };
        let e = ease("power2.out").at(((mono - start) / length).clamp(0.0, 1.0));
        from * (1.0 - e) + to * e
    }
    /// Puts the caret in `field` with its whole value selected, as Tab does in any form.
    pub(super) fn focus_on(&mut self, field: Field) {
        self.focus = Some(field);
        self.cursor = self.values[index(field)].len();
        self.selected = true;
    }
    /// Tab and Shift+Tab: the next or previous field that can be edited, wrapping around.
    fn tab(&mut self, back: bool) {
        let fields: Vec<Field> = FIELDS
            .into_iter()
            .filter(|f| self.draft.lunch_enabled || !matches!(f, Field::LunchStart | Field::LunchEnd))
            .filter(|f| row_of(Id::Field(*f)).is_some_and(|row| self.lit(row)))
            .collect();
        if fields.is_empty() {
            return;
        }
        let count = fields.len();
        let next = match self.focus.and_then(|focus| fields.iter().position(|&f| f == focus)) {
            Some(at) if back => (at + count - 1) % count,
            Some(at) => (at + 1) % count,
            None if back => count - 1,
            None => 0,
        };
        self.focus_on(fields[next]);
    }
    pub(super) fn key(&mut self, key: Key) {
        if matches!(key, Key::Tab | Key::BackTab) {
            return self.tab(key == Key::BackTab);
        }
        let Some(field) = self.focus else { return };
        let value = &mut self.values[index(field)];
        // shortcut: movement uses Unicode scalars; add grapheme segmentation if combined-character editing is needed.
        let left = value[..self.cursor].char_indices().next_back().map_or(0, |(i, _)| i);
        let right = self.cursor + value[self.cursor..].chars().next().map_or(0, char::len_utf8);
        match key {
            Key::SelectAll => {
                self.selected = true;
                self.cursor = value.len();
                return;
            }
            // Handled before a field is needed: Tab above, Enter and Escape by the widget.
            Key::Tab | Key::BackTab | Key::Enter | Key::Escape => return,
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = value.len(),
            Key::Left => self.cursor = if self.selected { 0 } else { left },
            Key::Right => self.cursor = if self.selected { value.len() } else { right },
            Key::Backspace | Key::Delete => {
                if self.selected {
                    value.clear();
                    self.cursor = 0;
                } else if key == Key::Backspace {
                    value.replace_range(left..self.cursor, "");
                    self.cursor = left;
                } else {
                    value.replace_range(self.cursor..right, "");
                }
            }
        }
        self.selected = false;
    }
    pub(super) fn text(&mut self, text: &str) {
        let Some(field) = self.focus else { return };
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() {
            return;
        }
        let value = &mut self.values[index(field)];
        if self.selected {
            value.clear();
            self.cursor = 0;
        }
        value.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.selected = false;
    }
    fn scroll(&self, field: Field, rect: Rect, measure: &dyn TextMeasure) -> f32 {
        if self.focus != Some(field) {
            return 0.0;
        }
        (measure.width(&self.values[index(field)][..self.cursor], font(field), 13.0, 400) - rect.w + 1.0).max(0.0)
    }
    fn validate(&mut self, now: Now) -> Option<Settings> {
        self.invalid = [None; 9];
        let mut draft = self.draft.clone();
        let language = draft.language;
        match self.values[index(Field::AttendedDays)].trim().parse::<u32>() {
            Ok(days) if days <= 31 => draft.attended_days = days,
            _ => reject(&mut self.invalid, Field::AttendedDays, language.text("err.attended")),
        }
        for (field, target, why) in [
            (
                Field::MonthlySalary,
                &mut draft.monthly_salary,
                language.text("err.salary_nan"),
            ),
            (
                Field::PayDays,
                &mut draft.pay_days_per_month,
                language.text("err.paydays_nan"),
            ),
            (Field::GoalAmount, &mut draft.goal_amount, language.text("err.wish_nan")),
        ] {
            match self.values[index(field)].trim().parse::<f64>() {
                Ok(n) if n.is_finite() && n >= 0.0 => *target = n,
                _ => reject(&mut self.invalid, field, why),
            }
        }
        for (field, target) in [
            (Field::WorkStart, &mut draft.work_start),
            (Field::WorkEnd, &mut draft.work_end),
            (Field::LunchStart, &mut draft.lunch_start),
            (Field::LunchEnd, &mut draft.lunch_end),
        ] {
            if matches!(field, Field::LunchStart | Field::LunchEnd) && !draft.lunch_enabled {
                continue;
            }
            if let Some(n) = time(&self.values[index(field)]) {
                *target = n;
            } else {
                reject(&mut self.invalid, field, language.text("err.time"));
            }
        }
        draft.goal_name = self.values[index(Field::GoalName)].trim().to_string();
        // No name is no wish. A named wish needs a price, or it would count as reached at once.
        if !draft.goal_name.is_empty() && draft.goal_amount == 0.0 {
            reject(&mut self.invalid, Field::GoalAmount, language.text("err.wish_zero"));
        }
        // Ask the salary core whether each combination is usable, including overflow and lunch fallback.
        let mut probe = draft.clone();
        probe.lunch_enabled = false;
        probe.monthly_salary = 1.0;
        probe.pay_days_per_month = 1.0;
        let schedule = salary::compute(&probe, now.wall);
        let pay = language.text("err.pay_range");
        if schedule.total_hours == 0.0 {
            reject(&mut self.invalid, Field::WorkStart, language.text("err.hours_order"));
            reject(&mut self.invalid, Field::WorkEnd, language.text("err.hours_order"));
        } else {
            probe.monthly_salary = draft.monthly_salary;
            probe.pay_days_per_month = draft.pay_days_per_month;
            if salary::compute(&probe, now.wall).total_hours == 0.0 {
                reject(&mut self.invalid, Field::MonthlySalary, pay);
                reject(&mut self.invalid, Field::PayDays, pay);
            }
            probe.monthly_salary = 1.0;
            probe.pay_days_per_month = 1.0;
            probe.lunch_enabled = draft.lunch_enabled;
            if draft.lunch_enabled {
                let hours = salary::compute(&probe, now.wall).total_hours;
                if hours == schedule.total_hours || hours == 0.0 {
                    reject(&mut self.invalid, Field::LunchStart, language.text("err.lunch_range"));
                    reject(&mut self.invalid, Field::LunchEnd, language.text("err.lunch_range"));
                }
            }
        }
        if self.invalid.iter().all(Option::is_none) && salary::compute(&draft, now.wall).total_hours == 0.0 {
            reject(&mut self.invalid, Field::MonthlySalary, pay);
            reject(&mut self.invalid, Field::PayDays, pay);
        }
        self.invalid.iter().all(Option::is_none).then_some(draft)
    }
    /// How far below its place `row` is while the page arrives.
    fn entry(&self, row: usize, mono: f64) -> f32 {
        let t = ((mono - self.entered - ROW_DELAY - row as f64 * ROW_STAGGER) / ROW_DURATION).clamp(0.0, 1.0);
        8.0 * (1.0 - ease("power2.out").at(t) as f32)
    }
    fn offset(&self, row: usize, mono: f64) -> f32 {
        let shift = self.steps.map_or(0.0, |steps| {
            mix(
                shift_at(steps.from, row),
                shift_at(steps.step, row),
                self.step_ease(mono),
            )
        });
        self.entry(row, mono) + shift
    }
    // CSS's default `ease`: cubic-bezier(.25,.1,.25,1) on the switch thumb's left position.
    fn knob(&self, index: usize, mono: f64) -> f32 {
        let knob = self.knobs[index];
        let x = ((mono - knob.start) / HOVER_DURATION).clamp(0.0, 1.0) as f32;
        if x == 0.0 || x == 1.0 {
            return mix(knob.from, f32::from(knob.on), x);
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..20 {
            let t = (lo + hi) / 2.0;
            let bx = 0.75 * (1.0 - t) * t + t * t * t;
            if bx < x {
                lo = t;
            } else {
                hi = t;
            }
        }
        let t = (lo + hi) / 2.0;
        let y = 0.3 * (1.0 - t) * (1.0 - t) * t + 3.0 * (1.0 - t) * t * t + t * t * t;
        mix(knob.from, f32::from(knob.on), y)
    }
}

impl Widget {
    pub(super) fn focus_field(&mut self, x: f32, y: f32, now: Now) {
        if self.view != View::Settings || self.change.is_some() {
            return;
        }
        let hit = self
            .settings_controls(self.pose(now).0, now.mono)
            .into_iter()
            .find(|(id, rect, on)| *on && matches!(id, Id::Field(_)) && rect.contains(x, y));
        let Some(page) = &mut self.page else { return };
        let Some((Id::Field(field), rect, _)) = hit else {
            page.focus = None;
            return;
        };
        let rect = text_box(page.draft.language, field, rect, self.measure.as_ref());
        let offset = page.scroll(field, rect, self.measure.as_ref());
        let value = &page.values[index(field)];
        let position = x - rect.x + offset;
        let mut cursor = 0;
        let mut previous = 0.0;
        for (i, c) in value.char_indices() {
            let end = i + c.len_utf8();
            let width = self.measure.width(&value[..end], font(field), 13.0, 400);
            if position < (previous + width) / 2.0 {
                break;
            }
            cursor = end;
            previous = width;
        }
        page.focus = Some(field);
        page.cursor = cursor;
        page.selected = false;
    }

    /// The focused text caret in scene DIPs, for the Shell's IME composition and candidate windows.
    pub fn caret_rect(&self, now: Now) -> Option<Rect> {
        if self.view != View::Settings || self.change.is_some() {
            return None;
        }
        let page = self.page.as_ref()?;
        let field = page.focus?;
        let (_, rect, _) = self
            .settings_controls(self.pose(now).0, now.mono)
            .into_iter()
            .find(|(id, _, on)| *id == Id::Field(field) && *on)?;
        let text = text_box(page.draft.language, field, rect, self.measure.as_ref());
        let width = self
            .measure
            .width(&page.values[index(field)][..page.cursor], font(field), 13.0, 400);
        Some(Rect::new(
            text.x + width - page.scroll(field, text, self.measure.as_ref()),
            rect.y + 6.0,
            1.0,
            16.0,
        ))
    }

    pub(super) fn settings_action(&self, save: bool, mono: f64) -> Rect {
        let width = |text, weight| 36.0 + self.measure.width(text, Font::Ui, 13.0, weight);
        let save_width = width(self.save_label(), 700);
        let language = self
            .page
            .as_ref()
            .map_or(self.settings.language, |page| page.draft.language);
        let cancel_width = width(language.text("btn.cancel"), 400);
        let offset = self.page.as_ref().map_or(0.0, |p| p.offset(8, mono));
        if save {
            Rect::new(RIGHT - save_width, 424.0 + offset, save_width, 32.0)
        } else {
            Rect::new(
                RIGHT - save_width - 4.0 - cancel_width,
                424.0 + offset,
                cancel_width,
                32.0,
            )
        }
    }

    pub(super) fn settings_controls(&self, pose: Pose, mono: f64) -> Vec<(Id, Rect, bool)> {
        let Some(page) = &self.page else { return Vec::new() };
        let mut controls = Vec::new();
        // The bottom border leaves the row's height less 1 for centring the 28-high controls.
        let top = |row| {
            let (at, height) = page.place(row);
            ROW_TOP + at + (height - 29.0) / 2.0 + page.offset(row, mono)
        };
        let plain = page.steps.is_none();
        let dash = self.measure.width("–", Font::Ui, 13.0, 400);
        for (field, row, x, width) in [
            (Field::MonthlySalary, 0, CONTROL_X, 120.0),
            (Field::PayDays, 1, CONTROL_X, 96.0),
            (Field::AttendedDays, 1, RIGHT - 62.0, 62.0),
            (Field::WorkStart, 2, CONTROL_X, 88.0),
            (Field::WorkEnd, 2, CONTROL_X + 104.0 + dash, 88.0),
            (Field::LunchStart, 3, CONTROL_X, 88.0),
            (Field::LunchEnd, 3, CONTROL_X + 104.0 + dash, 88.0),
            (Field::GoalName, 6, CONTROL_X, 136.0),
            (Field::GoalAmount, 6, CONTROL_X + 144.0, 96.0),
        ] {
            let enabled = !matches!(field, Field::LunchStart | Field::LunchEnd) || page.draft.lunch_enabled;
            controls.push((
                Id::Field(field),
                Rect::new(x, top(row), width, 28.0),
                pose.page == 1.0 && enabled && page.lit(row),
            ));
        }
        for (toggle, row) in [(Toggle::Lunch, 3), (Toggle::AlternateWeeks, 5), (Toggle::AutoStart, 7)] {
            // On the plain page 大小周 shares its row with 开机自启 and its switch stands where controls start.
            let x = if plain && toggle == Toggle::AlternateWeeks {
                CONTROL_X
            } else {
                RIGHT - 32.0
            };
            controls.push((
                Id::Toggle(toggle),
                Rect::new(x, top(row) + 5.0, 32.0, 18.0),
                pose.page == 1.0 && page.lit(row),
            ));
        }
        // Calendar and language: three choices each, laid out like the weekday chips with 8 between.
        let language = page.draft.language;
        let calendars = CALENDARS.map(|(_, id)| language.text(id));
        for (row, labels) in [(8, calendars), (9, LANGUAGE_NAMES)] {
            let mut x = CONTROL_X;
            for (i, label) in labels.into_iter().enumerate() {
                let width = self.measure.width(label, Font::Ui, 12.0, 400) + 20.0;
                let id = if row == 8 {
                    Id::CalendarChip(i as u8)
                } else {
                    Id::LanguageChip(i as u8)
                };
                controls.push((id, Rect::new(x, top(row), width, 28.0), pose.page == 1.0 && plain));
                x += width + 8.0;
            }
        }
        for day in 0..7 {
            controls.push((
                Id::WeekdayChip(day),
                Rect::new(CONTROL_X + f32::from(day) * 33.0, top(4), 28.0, 28.0),
                pose.page == 1.0 && page.lit(4),
            ));
        }
        controls
    }

    pub(super) fn settings_page(&self, list: &mut List, pose: Pose, mono: f64, controls: &[(Id, Rect, bool)]) {
        let Some(page) = &self.page else { return };
        let draft = &page.draft;
        let language = draft.language;
        let rect = Rect::new(0.0, TITLE_HEIGHT, 360.0, 416.0 * pose.page);
        list.push(Id::SettingsPage, Kind::PushClip { rect, radius: 0.0 });
        list.fill(Id::SettingsPage, rect, 0.0, PANEL.bg);
        let rows = list.0.len();
        let plain = page.steps.is_none();
        for (row, label) in LABELS.iter().enumerate() {
            let (at, height) = page.place(row);
            let top = ROW_TOP + at + page.offset(row, mono);
            let id = Id::SettingsRow(row as u8);
            // On the plain page 开机自启 is the right half of 大小周's row: its name before its switch.
            let shared = plain && row == 7;
            if !shared {
                list.fill(
                    id,
                    Rect::new(20.0, top + height - 1.0, 320.0, 1.0),
                    0.0,
                    Color::rgba(0, 0, 0, 0.07),
                );
            }
            list.text(
                id,
                language.text(label),
                (if shared { RIGHT - 32.0 - 8.0 } else { 20.0 }, top),
                if shared { Align::Right } else { Align::Left },
                (13.0, 400, height - 1.0),
                Color::hex(0x3A3A3A, 1.0),
            );
            if row == 1 {
                list.text(
                    id,
                    language.text("set.attended"),
                    (RIGHT - 62.0 - 8.0, top),
                    Align::Right,
                    (13.0, 400, height - 1.0),
                    Color::hex(0x3A3A3A, 1.0),
                );
            }
            if row == 2 || row == 3 {
                list.text(
                    id,
                    "–",
                    (CONTROL_X + 96.0, top),
                    Align::Left,
                    (13.0, 400, height - 1.0),
                    Color::hex(0x9A9A9A, 1.0),
                );
            }
        }
        for &(id, rect, _) in controls {
            match id {
                Id::Field(field) => {
                    let value = &page.values[index(field)];
                    let suffix = suffix(language, field);
                    let opacity = if matches!(field, Field::LunchStart | Field::LunchEnd) && !draft.lunch_enabled {
                        0.45
                    } else {
                        1.0
                    };
                    list.fill(id, rect, 6.0, Color::rgba(255, 255, 255, 0.55 * opacity));
                    list.push(
                        id,
                        Kind::Border {
                            rect,
                            radius: 6.0,
                            color: if opacity == 1.0 && page.invalid[index(field)].is_some() {
                                ERROR
                            } else if page.focus == Some(field) {
                                GREEN
                            } else {
                                Color::rgba(0, 0, 0, 0.15 * opacity)
                            },
                            width: 1.0,
                        },
                    );
                    let text_rect = text_box(page.draft.language, field, rect, self.measure.as_ref());
                    let text_x = text_rect.x - page.scroll(field, text_rect, self.measure.as_ref());
                    list.push(
                        id,
                        Kind::PushClip {
                            rect: text_rect,
                            radius: 0.0,
                        },
                    );
                    if page.focus == Some(field) && page.selected {
                        let width = self.measure.width(value, font(field), 13.0, 400);
                        list.fill(
                            id,
                            Rect::new(text_x, rect.y + 5.0, width, 18.0),
                            0.0,
                            Color::hex(0xCCE8FF, 1.0),
                        );
                    }
                    list.text_as(
                        id,
                        font(field),
                        value,
                        (text_x, rect.y),
                        Align::Left,
                        (13.0, 400, rect.h),
                        Color { a: opacity, ..INK },
                    );
                    if page.focus == Some(field) && !page.selected {
                        let width = self.measure.width(&value[..page.cursor], font(field), 13.0, 400);
                        list.fill(id, Rect::new(text_x + width, rect.y + 6.0, 1.0, 16.0), 0.0, INK);
                    }
                    list.push(id, Kind::PopClip);
                    if !suffix.is_empty() {
                        list.text(
                            id,
                            suffix,
                            (rect.right() - 11.0, rect.y),
                            Align::Right,
                            (12.0, 400, rect.h),
                            Color::hex(0x9A9A9A, opacity),
                        );
                    }
                }
                Id::Toggle(toggle) => {
                    let index = match toggle {
                        Toggle::Lunch => 0,
                        Toggle::AlternateWeeks => 1,
                        Toggle::AutoStart => 2,
                    };
                    let on = page.knobs[index].on;
                    list.fill(id, rect, 9.0, if on { GREEN } else { Color::rgba(0, 0, 0, 0.14) });
                    list.fill(
                        id,
                        Rect::new(rect.x + 2.0 + 14.0 * page.knob(index, mono), rect.y + 2.0, 14.0, 14.0),
                        7.0,
                        WHITE,
                    );
                }
                Id::WeekdayChip(_) | Id::CalendarChip(_) | Id::LanguageChip(_) => {
                    let (on, label) = match id {
                        Id::WeekdayChip(day) => (
                            draft.work_days[usize::from((day + 1) % 7)],
                            language.daychips()[usize::from(day)],
                        ),
                        Id::CalendarChip(i) => {
                            let (calendar, label) = CALENDARS[usize::from(i)];
                            (draft.calendar == calendar, language.text(label))
                        }
                        Id::LanguageChip(i) => (
                            draft.language == LANGUAGES[usize::from(i)],
                            LANGUAGE_NAMES[usize::from(i)],
                        ),
                        _ => continue,
                    };
                    list.fill(id, rect, 7.0, if on { GREEN } else { Color::rgba(255, 255, 255, 0.55) });
                    list.push(
                        id,
                        Kind::Border {
                            rect,
                            radius: 7.0,
                            color: if on { GREEN } else { Color::rgba(0, 0, 0, 0.15) },
                            width: 1.0,
                        },
                    );
                    list.text(
                        id,
                        label,
                        (rect.x + rect.w / 2.0, rect.y),
                        Align::Center,
                        (12.0, 400, rect.h),
                        if on { WHITE } else { INK },
                    );
                }
                _ => {}
            }
        }
        if page.steps.is_some() {
            for item in &mut list.0[rows..] {
                if let Some(row) = row_of(item.id) {
                    fade(&mut item.kind, page.row_alpha(row, mono));
                }
            }
            self.step_guide(list, page, mono);
            // The rows end above the buttons: what moves past them goes under this band.
            list.fill(
                Id::SettingsPage,
                Rect::new(0.0, TITLE_HEIGHT + ROWS_END, 360.0, 416.0 - ROWS_END),
                0.0,
                PANEL.bg,
            );
        }
        for &(id, rect, _) in controls {
            if matches!(id, Id::SaveButton | Id::CancelButton) {
                let save = id == Id::SaveButton;
                list.fill(
                    id,
                    rect,
                    8.0,
                    if save {
                        // Lighter under the pointer, on the same 0.15 s as the cancel button's plate.
                        tinted(GREEN, [(WHITE, 0.16 * self.hover_ratio(id, mono)), (WHITE, 0.0)])
                    } else {
                        Color::rgba(0, 0, 0, 0.06 * self.hover_ratio(id, mono))
                    },
                );
                list.text(
                    id,
                    if save {
                        self.save_label()
                    } else {
                        language.text("btn.cancel")
                    },
                    (rect.x + rect.w / 2.0, rect.y),
                    Align::Center,
                    (13.0, if save { 700 } else { 400 }, rect.h),
                    if save { WHITE } else { Color::hex(0x3A3A3A, 1.0) },
                );
            }
        }
        // One reason at a time, on the buttons' row: the first rejected field's.
        if let Some(why) = page.invalid.iter().flatten().next() {
            list.text(
                Id::SettingsError,
                why,
                (20.0, 424.0 + page.offset(8, mono)),
                Align::Left,
                (12.0, 400, 32.0),
                ERROR,
            );
        }
        list.push(Id::SettingsPage, Kind::PopClip);
    }

    /// "保存", or "下一步" on the guide's first three steps.
    fn save_label(&self) -> &'static str {
        // In the language picked on the page, like the rest of it.
        let language = self
            .page
            .as_ref()
            .map_or(self.settings.language, |page| page.draft.language);
        match self.page.as_ref().and_then(|page| page.steps) {
            Some(steps) if steps.step < 3 => language.text("btn.next"),
            _ => language.text("btn.save"),
        }
    }

    /// A click on the save button. The plain page: true, go on and save. The guide: its lit step's
    /// fields are checked; the first three steps then light the next one, the last one ends the guide
    /// and saves.
    pub(super) fn step_accepted(&mut self, now: Now) -> bool {
        let Some(page) = &mut self.page else { return true };
        let Some(steps) = page.steps else { return true };
        let valid = page.validate(now).is_some();
        if steps.step == 3 {
            if valid {
                self.guide_done();
            }
            return valid;
        }
        for (i, field) in FIELDS.into_iter().enumerate() {
            if row_of(Id::Field(field)).is_some_and(|row| row / 2 != steps.step) {
                page.invalid[i] = None;
            }
        }
        if page.invalid.iter().all(Option::is_none) {
            page.next(now.mono);
        }
        false
    }

    /// The lit step's heading, and under its two rows what its values mean.
    fn step_guide(&self, list: &mut List, page: &Page, mono: f64) {
        let Some(steps) = page.steps else { return };
        let language = page.draft.language;
        let t = mono - steps.since;
        let run = |name, at: f64, length: f64| ease(name).at(((t - at) / length).clamp(0.0, 1.0)) as f32;
        let (step, alpha) = if steps.from != steps.step && t < STEP_FADE.0 {
            (steps.from, 1.0 - run("power1.in", 0.0, STEP_FADE.0))
        } else {
            (steps.step, run("power2.out", STEP_FADE.1, STEP_FADE.2))
        };
        let place = mix(steps.from as f32, steps.step as f32, page.step_ease(mono));
        let top = TITLE_HEIGHT + 4.0 + ROW_HEIGHT * place + page.entry(2 * steps.step, mono);
        let first = list.0.len();
        let id = Id::SettingsGuide;
        let grey = Color::hex(0x9A9A9A, 1.0);
        list.text(
            id,
            language.text(HEADS[step]),
            (20.0, top),
            Align::Left,
            (14.0, 600, 38.0),
            INK,
        );
        list.text_as(
            id,
            Font::Mono,
            &format!("{}/4", step + 1),
            (RIGHT, top),
            Align::Right,
            (12.0, 400, 38.0),
            grey,
        );
        // A `.abs` span of the preview: `top` is the top of its 1.3em line box.
        let y = top + STEP_HEAD + 2.0 * ROW_HEIGHT + 4.0;
        let text = |list: &mut List, font, text: &str, x: f32, top: f32, align, size: f32, weight, color| {
            list.text_as(id, font, text, (x, y + top), align, (size, weight, size * 1.3), color);
        };
        let value = |field| page.values[index(field)].trim();
        match step {
            0 => {
                // A coin that pops with every second's pay, what a second is worth, and the month so far.
                let beat = if self.snapshot.state == WorkState::Working {
                    pop(mono - self.tween.start, 1.12)
                } else {
                    1.0
                };
                list.push(
                    id,
                    Kind::Image {
                        image: Image::Coin,
                        rect: super::scaled(Rect::new(20.0, y + 14.0, 30.0, 30.0), beat),
                        opacity: 1.0,
                    },
                );
                text(
                    list,
                    Font::Ui,
                    language.text("pre.per_second"),
                    60.0,
                    8.0,
                    Align::Left,
                    11.5,
                    400,
                    MUTED,
                );
                let rate = format!("¥{:.4}", page.slide(RATE, mono));
                text(list, Font::Mono, &rate, 60.0, 24.0, Align::Left, 19.0, 600, INK);
                text(
                    list,
                    Font::Ui,
                    language.text("pre.month"),
                    RIGHT,
                    8.0,
                    Align::Right,
                    11.5,
                    400,
                    MUTED,
                );
                let month = format!("¥{:.2}", page.slide(MONTH, mono));
                text(list, Font::Mono, &month, RIGHT, 27.0, Align::Right, 15.0, 500, INK);
            }
            1 => {
                // The day as a strip from 0 to 24: the working hours, and the lunch cut out of them.
                let [start, end, lunch, back] = [WORK, WORK + 1, LUNCH, LUNCH + 1].map(|i| page.slide(i, mono) as f32);
                list.fill(
                    id,
                    Rect::new(20.0, y + 26.0, 320.0, 6.0),
                    3.0,
                    Color::rgba(0, 0, 0, 0.12),
                );
                list.fill(id, Rect::new(20.0 + start, y + 26.0, end - start, 6.0), 3.0, GREEN);
                list.fill(
                    id,
                    Rect::new(20.0 + lunch, y + 26.0, back - lunch, 6.0),
                    0.0,
                    Color::rgba(247, 246, 243, 0.75),
                );
                if page.hours > 0.0 {
                    for (field, x) in [
                        (Field::WorkStart, (start - 16.0).max(0.0)),
                        (Field::WorkEnd, (end - 16.0).min(232.0)),
                    ] {
                        let clock = time(value(field)).map(super::panel::clock_text).unwrap_or_default();
                        text(list, Font::Mono, &clock, 20.0 + x, 4.0, Align::Left, 11.5, 400, INK);
                    }
                    let hours = language.format(
                        "pre.hours",
                        &[("h", ((page.hours * 100.0).round() / 100.0).to_string())],
                    );
                    text(list, Font::Ui, &hours, RIGHT, 2.0, Align::Right, 13.0, 600, INK);
                }
                for (mark, x, align) in [
                    ("0", 20.0, Align::Left),
                    ("12", 180.0, Align::Center),
                    ("24", RIGHT, Align::Right),
                ] {
                    text(list, Font::Mono, mark, x, 37.0, align, 11.0, 400, MUTED);
                }
            }
            2 => {
                // Seven dots under the seven chips. With alternate weeks a second row slides in: the big
                // week with its Saturday, the small week without.
                let days: [bool; 7] = std::array::from_fn(|i| page.draft.work_days[(i + 1) % 7]);
                let count = days.iter().filter(|on| **on).count();
                let weeks = page.slide(WEEKS, mono) as f32;
                let big = page.draft.alternate_weeks && !page.draft.work_days[6];
                for (row, top, alpha) in [
                    (0, 10.0 + 12.0 * (1.0 - weeks), 1.0),
                    (1, 34.0 - 8.0 * (1.0 - weeks), weeks),
                ] {
                    if alpha <= 0.0 {
                        continue;
                    }
                    let label = match (row, big) {
                        (0, true) => language.format("pre.bigweek", &[("n", (count + 1).to_string())]),
                        (0, false) => language.format("pre.week", &[("n", count.to_string())]),
                        _ => language.format("pre.smallweek", &[("n", count.to_string())]),
                    };
                    let tint = |color: Color| Color {
                        a: color.a * alpha,
                        ..color
                    };
                    text(
                        list,
                        Font::Ui,
                        &label,
                        20.0,
                        top - 2.0,
                        Align::Left,
                        11.5,
                        400,
                        tint(MUTED),
                    );
                    for (i, on) in days.into_iter().enumerate() {
                        let rect = Rect::new(CONTROL_X + 8.0 + 33.0 * i as f32, y + top, 12.0, 12.0);
                        if on || (row == 0 && big && i == 5) {
                            list.fill(id, rect, 6.0, tint(GREEN));
                        } else {
                            list.push(
                                id,
                                Kind::Border {
                                    rect,
                                    radius: 6.0,
                                    color: tint(Color::rgba(0, 0, 0, 0.2)),
                                    width: 1.5,
                                },
                            );
                        }
                    }
                }
            }
            _ => {
                // The wish's bar with one day's pay on it, and how many such days it takes.
                let name = value(Field::GoalName);
                list.push(
                    id,
                    Kind::PushClip {
                        rect: Rect::new(20.0, y, 200.0, 30.0),
                        radius: 0.0,
                    },
                );
                if name.is_empty() {
                    text(
                        list,
                        Font::Ui,
                        language.text("pre.nowish"),
                        20.0,
                        6.0,
                        Align::Left,
                        13.0,
                        400,
                        grey,
                    );
                } else {
                    text(list, Font::Typed, name, 20.0, 6.0, Align::Left, 13.0, 400, INK);
                }
                list.push(id, Kind::PopClip);
                if page.days_to > 0.0 {
                    let days = language.format("pre.days_to", &[("n", page.days_to.to_string())]);
                    text(list, Font::Ui, &days, RIGHT, 7.0, Align::Right, 11.5, 400, MUTED);
                }
                let track = Rect::new(20.0, y + 36.0, 302.0, 4.0);
                list.fill(id, track, 2.0, Color::rgba(0, 0, 0, 0.12));
                let done = track.w * page.slide(FILL, mono) as f32;
                list.fill(id, Rect::new(track.x, track.y, done, 4.0), done.min(4.0) / 2.0, BROWN);
                list.push(
                    id,
                    Kind::Icon {
                        icon: Icon::Flag,
                        rect: Rect::new(326.0, y + 26.0, 14.0, 15.0),
                        color: BROWN,
                        rotation: 0.0,
                    },
                );
            }
        }
        for item in &mut list.0[first..] {
            fade(&mut item.kind, alpha);
        }
    }

    pub(super) fn toggle_setting(&mut self, id: Id, mono: f64) {
        let Some(page) = &mut self.page else { return };
        match id {
            Id::Toggle(toggle) => {
                let index = TOGGLES.iter().position(|&t| t == toggle).unwrap_or(0);
                let from = page.knob(index, mono);
                let value = match toggle {
                    Toggle::Lunch => &mut page.draft.lunch_enabled,
                    Toggle::AlternateWeeks => &mut page.draft.alternate_weeks,
                    Toggle::AutoStart => &mut page.draft.auto_start,
                };
                *value = !*value;
                page.knobs[index] = Hover {
                    start: mono,
                    from,
                    on: *value,
                };
                if toggle == Toggle::Lunch && !page.draft.lunch_enabled {
                    if matches!(page.focus, Some(Field::LunchStart | Field::LunchEnd)) {
                        page.focus = None;
                    }
                    page.invalid[5..7].fill(None);
                }
            }
            Id::WeekdayChip(day) if day < 7 => {
                let value = &mut page.draft.work_days[usize::from((day + 1) % 7)];
                *value = !*value;
            }
            Id::CalendarChip(i) if i < 3 => page.draft.calendar = CALENDARS[usize::from(i)].0,
            // The page itself shows the picked language at once; the rest follows the save.
            Id::LanguageChip(i) if i < 3 => page.draft.language = LANGUAGES[usize::from(i)],
            _ => {}
        }
    }

    /// The tray flipped auto-start: an open page follows, or saving it would undo that.
    pub(super) fn follow_auto_start(&mut self, mono: f64) {
        if self
            .page
            .as_ref()
            .is_some_and(|page| page.draft.auto_start != self.settings.auto_start)
        {
            self.toggle_setting(Id::Toggle(Toggle::AutoStart), mono);
        }
    }

    pub(super) fn save_page(&mut self, now: Now) -> bool {
        let Some(page) = &mut self.page else { return false };
        let Some(draft) = page.validate(now) else { return false };
        if self.settings.auto_start != draft.auto_start {
            self.ops.push(super::WindowOp::SetAutoStart(draft.auto_start));
        }
        // Apply only page-owned values, keeping the current window position and pin.
        self.settings.lunch_enabled = draft.lunch_enabled;
        self.settings.alternate_weeks = draft.alternate_weeks;
        self.settings.auto_start = draft.auto_start;
        self.settings.work_days = draft.work_days;
        self.settings.calendar = draft.calendar;
        self.settings.language = draft.language;
        self.settings.monthly_salary = draft.monthly_salary;
        self.settings.pay_days_per_month = draft.pay_days_per_month;
        // Only the month total reads this; the wish's savings are counted on their own.
        self.settings.attended_days = draft.attended_days;
        self.settings.work_start = draft.work_start;
        self.settings.work_end = draft.work_end;
        self.settings.lunch_start = draft.lunch_start;
        self.settings.lunch_end = draft.lunch_end;
        let old = self.settings.clone();
        self.settings.goal_name = draft.goal_name;
        self.settings.goal_amount = draft.goal_amount;
        salary::change_wish(&old, &mut self.settings, &self.holidays, whole_second(now.wall));
        self.save();
        let reached = self.snapshot.goal_reached;
        self.recompute(whole_second(now.wall), now);
        self.advance(now);
        if self.snapshot.goal_reached && !reached && !self.wish_unset() {
            // The price went under the savings: the egg plays once the page has closed.
            self.play(false, now.mono + super::DURATION);
        }
        true
    }

    pub(super) fn hover_ratio(&self, id: Id, mono: f64) -> f32 {
        hover_index(id).map_or(0.0, |i| self.button_hover[i].at(mono))
    }
    pub(super) fn update_button_hover(&mut self, now: Now) {
        let id = self.hover.and_then(|(x, y)| self.hit(x, y + self.height(now), now));
        for (i, button) in [Id::CancelButton, Id::SaveButton].into_iter().enumerate() {
            self.button_hover[i].set(id == Some(button), now.mono);
        }
    }
    pub(super) fn settings_moving(&self, mono: f64) -> bool {
        self.button_hover.iter().any(|h| h.moving(mono))
            || self.page.as_ref().is_some_and(|page| {
                (self.view == View::Settings && mono < page.entered + ROW_DELAY + 9.0 * ROW_STAGGER + ROW_DURATION)
                    || page.knobs.iter().any(|k| k.moving(mono))
                    || page
                        .steps
                        .is_some_and(|steps| mono < steps.since + STEP_FADE.1 + STEP_FADE.2)
                    || page.slides.iter().any(|slide| mono < slide.start + SLIDE_FILL)
            })
    }
}

fn hover_index(id: Id) -> Option<usize> {
    [Id::CancelButton, Id::SaveButton]
        .iter()
        .position(|&button| button == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::salary::{DateTime, hm};
    use crate::widget::{Pointer, WindowOp};

    struct Measure;
    impl TextMeasure for Measure {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size / 2.0
        }
    }
    fn now(seconds: f64) -> Now {
        Now {
            wall: DateTime::new(2026, 11, 10, 10, 0, seconds),
            mono: seconds,
        }
    }
    fn click(w: &mut Widget, id: Id, t: Now) {
        let Some(rect) = w.scene(t).rect(id) else {
            panic!("missing {id:?}")
        };
        w.pointer(Pointer::Down, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, t);
        w.pointer(Pointer::Up, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, t);
    }
    fn open() -> Widget {
        let settings = Settings {
            is_expanded: true,
            ..Settings::default()
        };
        let mut w = Widget::new(settings, Box::new(Measure), now(0.0));
        click(&mut w, Id::Gear, now(0.0));
        w.tick(now(1.0));
        w.take_ops();
        w
    }
    fn edit(w: &mut Widget, field: Field, text: &str) {
        click(w, Id::Field(field), now(1.0));
        w.key(Key::SelectAll, now(1.0));
        w.key(Key::Backspace, now(1.0));
        w.text(text, now(1.0));
    }
    fn value(w: &Widget, field: Field) -> String {
        w.scene(now(1.0))
            .find(Id::Field(field))
            .find_map(|i| match &i.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }
    fn marked(w: &Widget, field: Field) -> bool {
        w.scene(now(1.0)).find(Id::Field(field)).any(|i| {
            matches!(i.kind,
            Kind::Border { color, .. } if color == ERROR)
        })
    }

    #[test]
    fn unicode_editing_selection_and_caret_stay_in_the_field() {
        let mut w = open();
        edit(&mut w, Field::GoalName, "轻舟🚢甲");
        w.key(Key::Left, now(1.0));
        w.key(Key::Backspace, now(1.0));
        assert_eq!(value(&w, Field::GoalName), "轻舟甲");
        w.key(Key::Home, now(1.0));
        w.key(Key::Delete, now(1.0));
        w.key(Key::Right, now(1.0));
        w.text("中", now(1.0));
        assert_eq!(value(&w, Field::GoalName), "舟中甲");
        w.key(Key::SelectAll, now(1.0));
        w.key(Key::Left, now(1.0));
        w.text("首", now(1.0));
        w.key(Key::End, now(1.0));
        w.text("尾", now(1.0));
        assert_eq!(value(&w, Field::GoalName), "首舟中甲尾");
        w.key(Key::SelectAll, now(1.0));
        w.key(Key::Right, now(1.0));
        w.key(Key::SelectAll, now(1.0));
        w.key(Key::Delete, now(1.0));
        assert_eq!(value(&w, Field::GoalName), "");
        w.text(&"中文".repeat(30), now(1.0));
        let Some(caret) = w.caret_rect(now(1.0)) else {
            panic!("missing caret")
        };
        assert!((103.0..228.0).contains(&caret.x));
        assert_eq!(value(&w, Field::GoalName), "中文".repeat(30));
        click(&mut w, Id::CancelButton, now(1.0));
        assert!(w.caret_rect(now(1.0)).is_none());
        assert_eq!(w.settings().goal_name, Settings::default().goal_name);
    }

    #[test]
    fn invalid_fields_are_all_marked_and_emit_no_operations() {
        let mut w = open();
        for (field, input) in [
            (Field::MonthlySalary, "NaN"),
            (Field::PayDays, "0"),
            (Field::GoalAmount, "inf"),
            (Field::GoalName, " "),
            (Field::WorkStart, "25:00"),
            (Field::LunchEnd, "12:60"),
        ] {
            edit(&mut w, field, input);
        }
        click(&mut w, Id::Toggle(Toggle::AutoStart), now(1.0));
        click(&mut w, Id::SaveButton, now(1.0));
        assert!(w.take_ops().is_empty());
        assert_eq!(w.view(), View::Settings);
        for field in [
            Field::MonthlySalary,
            Field::PayDays,
            Field::GoalAmount,
            Field::WorkStart,
            Field::LunchEnd,
        ] {
            assert!(marked(&w, field), "{field:?}");
        }
    }

    fn error(w: &Widget) -> Option<String> {
        w.scene(now(1.0)).find(Id::SettingsError).find_map(|i| match &i.kind {
            Kind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
    }

    #[test]
    fn a_refused_save_names_the_first_problem_until_a_save_goes_through() {
        let mut w = open();
        assert_eq!(error(&w), None);
        edit(&mut w, Field::WorkEnd, "08:00"); // Before the default 10:30 start.
        edit(&mut w, Field::GoalName, "轻舟"); // A named wish needs a price; no name is no wish.
        w.key(Key::Enter, now(1.0));
        assert_eq!(error(&w).as_deref(), Some("还没上班就下班，想得美"));
        assert!(marked(&w, Field::WorkStart) && marked(&w, Field::GoalAmount));
        edit(&mut w, Field::WorkEnd, "19:30");
        w.key(Key::Enter, now(1.0));
        assert_eq!(error(&w).as_deref(), Some("饼不白给，价钱要大于 0"));
        assert_eq!(w.view(), View::Settings);
        edit(&mut w, Field::GoalAmount, "88");
        w.key(Key::Enter, now(1.0));
        assert_eq!(w.view(), View::Panel);
        assert_eq!(w.settings().goal_name, "轻舟");
    }

    #[test]
    fn tab_walks_the_fields_that_can_be_edited_and_escape_cancels() {
        let mut w = open();
        w.key(Key::Tab, now(1.0));
        w.text("123", now(1.0)); // Tab selects the whole value, so typing replaces it.
        assert_eq!(value(&w, Field::MonthlySalary), "123");
        w.key(Key::BackTab, now(1.0));
        w.text("9", now(1.0));
        assert_eq!(value(&w, Field::GoalAmount), "9");
        click(&mut w, Id::Toggle(Toggle::Lunch), now(1.0));
        click(&mut w, Id::Field(Field::WorkEnd), now(1.0));
        w.key(Key::Tab, now(1.0));
        w.text("轻舟", now(1.0));
        assert_eq!(value(&w, Field::GoalName), "轻舟");
        w.key(Key::Escape, now(1.0));
        assert_eq!(w.view(), View::Panel);
        assert_eq!(w.settings().goal_name, Settings::default().goal_name);
    }

    #[test]
    fn the_wish_prompt_opens_the_settings_on_the_name_of_the_wish() {
        let settings = Settings {
            is_expanded: true,
            goal_name: String::new(),
            ..Settings::default()
        };
        let mut w = Widget::new(settings, Box::new(Measure), now(0.0));
        click(&mut w, Id::WishName, now(0.0));
        assert_eq!(w.view(), View::Settings);
        w.tick(now(1.0));
        w.text("轻舟", now(1.0));
        assert_eq!(value(&w, Field::GoalName), "轻舟");
    }

    #[test]
    fn disabled_lunch_ignores_an_already_invalid_draft() {
        let mut w = open();
        edit(&mut w, Field::LunchStart, "bad");
        click(&mut w, Id::Toggle(Toggle::Lunch), now(1.0));
        click(&mut w, Id::Field(Field::LunchStart), now(1.0));
        w.text("ignored", now(1.0));
        assert!(w.caret_rect(now(1.0)).is_none());
        click(&mut w, Id::SaveButton, now(1.0));
        assert!(!w.settings().lunch_enabled);
        assert_eq!(w.settings().lunch_start, Settings::default().lunch_start);
        assert_eq!(w.view(), View::Panel);
    }

    #[test]
    fn salary_core_rejects_overflow_after_subtracting_lunch() {
        let mut w = open();
        for (field, input) in [
            (Field::MonthlySalary, "1e308"),
            (Field::PayDays, "1"),
            (Field::LunchStart, "10:31"),
            (Field::LunchEnd, "19:00"),
        ] {
            edit(&mut w, field, input);
        }
        click(&mut w, Id::SaveButton, now(1.0));
        assert!(w.take_ops().is_empty());
        assert!(marked(&w, Field::MonthlySalary));
        assert_eq!(w.view(), View::Settings);
    }

    #[test]
    fn valid_save_orders_autostart_before_persistence_and_restarts_breathing() {
        let mut w = open(); // Default 10:30 start: before work.
        edit(&mut w, Field::WorkStart, "09:00");
        edit(&mut w, Field::GoalName, "轻舟");
        edit(&mut w, Field::GoalAmount, "10000");
        click(&mut w, Id::Toggle(Toggle::AutoStart), now(1.0));
        click(&mut w, Id::SaveButton, now(1.0));
        let ops = w.take_ops();
        assert!(matches!(
            ops.as_slice(),
            [WindowOp::SetAutoStart(true), WindowOp::SaveSettings(_)]
        ));
        assert_eq!(w.settings().work_start, hm(9, 0));
        assert_eq!(w.settings().goal_name, "轻舟");
        let expected = Widget::new(w.settings().clone(), Box::new(Measure), now(1.0));
        for id in [Id::Chip, Id::ChipDot, Id::Countdown, Id::WishRemaining] {
            let actual: Vec<_> = w.scene(now(1.0)).find(id).cloned().collect();
            let expected: Vec<_> = expected.scene(now(1.0)).find(id).cloned().collect();
            assert_eq!(actual, expected, "{id:?} recomputed at save");
        }
    }

    #[test]
    fn calendar_and_language_are_picked_from_three_chips_each_and_written_by_the_save() {
        use crate::salary::Calendar;
        use crate::strings::Language;
        let mut w = open();
        let s = w.scene(now(1.0));
        // Nine rows of 39: the two new ones are the seventh and eighth, the two switches share the ninth.
        let chip = |id| s.rect(id).unwrap();
        assert_eq!(chip(Id::CalendarChip(0)).y, ROW_TOP + 6.0 * 39.0 + 5.0);
        assert_eq!(chip(Id::LanguageChip(0)).y, ROW_TOP + 7.0 * 39.0 + 5.0);
        assert_eq!(
            chip(Id::Toggle(Toggle::AlternateWeeks)).y,
            chip(Id::Toggle(Toggle::AutoStart)).y
        );
        assert!(chip(Id::Toggle(Toggle::AutoStart)).bottom() < 424.0);
        // The chips stand side by side from where the controls start, inside the row.
        assert_eq!(chip(Id::LanguageChip(0)).x, CONTROL_X);
        assert!(chip(Id::LanguageChip(1)).x > chip(Id::LanguageChip(0)).right());
        assert!(chip(Id::LanguageChip(2)).right() <= RIGHT);

        click(&mut w, Id::CalendarChip(1), now(1.0));
        click(&mut w, Id::LanguageChip(2), now(1.0));
        // Nothing changes before the save.
        assert_eq!(
            (w.settings().calendar, w.settings().language),
            (Calendar::CN, Language::Zh)
        );
        click(&mut w, Id::SaveButton, now(1.0));
        assert_eq!(
            (w.settings().calendar, w.settings().language),
            (Calendar::JP, Language::En)
        );
        assert!(w.take_ops().iter().any(
            |op| matches!(op, WindowOp::SaveSettings(s) if s.calendar == Calendar::JP && s.language == Language::En)
        ));
    }
}
