//! The first-run guide (ticket 21), ported from `spike/proto-tour/index.html` with the variants the user
//! chose there: everything but the lit element dims to 0.14 with no outline, the amount sends off a
//! second's pay, the bar replays the day, the toggle ripples, the timeline's dot ripples, the month
//! total counts up, and the wish runs ahead to the day it is reached.
//!
//! Part A is a tour of the two views on a fixed sample, with one line per stop on a card above the
//! window. Part B is the settings page lit a group at a time (`settings.rs`). Nothing is saved until
//! the page is saved or cancelled, so a guide that was not finished starts again next time.

use super::eggs::pop;
use super::{
    DURATION, GREEN, INK, List, MINI, Now, TITLE_HEIGHT, View, Widget, WindowOp, ease, fade, mix, settings,
    whole_second,
};
use crate::salary::{self, Date, DateTime, Settings};
use crate::scene::{Align, Color, Font, Id, Item, Kind, Rect};

/// Opacity of everything that is not lit, reached in `DIM_TIME` on power1.out.
pub(super) const DIM: f32 = 0.14;
const DIM_TIME: f64 = 0.3;
/// A stop lasts `TEMPO`, or as long as its animation with `LEAD` before and `TAIL` after it.
const TEMPO: f64 = 3.5;
const LEAD: f64 = 0.45;
const TAIL: f64 = 0.5;
/// How long each stop's animation runs. The toggle's repeats until the click.
const ANIM: [f64; 6] = [3.9, 1.4, 0.0, 2.0, 1.3, 3.3];
/// The line of each stop, and the one the card ends on.
const TEXTS: [&str; 7] = ["tour.1", "tour.2", "tour.3", "tour.4", "tour.5", "tour.6", "tour.7"];
/// Which of the card's five dots is current at each stop: the timeline and the month total share one.
const DOTS: [usize; 6] = [0, 1, 2, 3, 3, 4];
/// The stop that waits for the user to expand the window.
const EXPAND: usize = 2;
const WISH: usize = 5;
/// After the stops: the card's last line, shown for `LAST_TIME`, and then the settings page.
const LAST: usize = 6;
const LAST_TIME: f64 = 1.4;
const OVER: usize = 7;

/// The card, in scene coordinates: 8 above the window. It comes and goes like the question about
/// missed workdays, and its line changes like the wish's (`eggs.rs`).
const CARD: Rect = Rect::new(22.0, -60.0, 316.0, 52.0);
const IN: (f64, f32) = (0.32, 8.0);
const OUT: (f64, f32) = (0.18, 6.0);
const ROLL: (f64, f64, f64, f32) = (0.14, 0.12, 0.22, 5.0);

/// The sample the tour runs on: a Wednesday afternoon, 15:00:00 when the tour starts.
const SAMPLE_DATE: Date = Date::new(2026, 11, 11);
const SAMPLE_SECS: f64 = 54_000.0;

// What dims together (the prototype's `data-g`).
const TITLE: u8 = 0;
const CHIP: u8 = 1;
const AMOUNT: u8 = 2;
const BAR: u8 = 3;
const COUNTDOWN: u8 = 4;
const TOGGLE: u8 = 5;
const CARD_BODY: u8 = 6;
const CLOCK: u8 = 7;
const TIMELINE: u8 = 8;
const WISH_ROW: u8 = 9;
const MONTH: u8 = 10;
const FOOTER: u8 = 11;
const LIT: [&[u8]; 6] = [
    &[AMOUNT],
    &[BAR, COUNTDOWN],
    &[TOGGLE],
    &[TIMELINE, COUNTDOWN],
    &[MONTH],
    &[WISH_ROW],
];

fn group(id: Id) -> Option<u8> {
    Some(match id {
        Id::AppIcon | Id::AppName | Id::Pin | Id::Gear | Id::TitleSeparator | Id::Close => TITLE,
        Id::Chip | Id::ChipDot => CHIP,
        Id::Coin | Id::CoinShine | Id::CoinRing | Id::AmountCurrency | Id::AmountInt | Id::AmountDec => AMOUNT,
        Id::Bar | Id::BarFill | Id::Percent => BAR,
        Id::Countdown => COUNTDOWN,
        Id::ExpandButton | Id::MiniButton => TOGGLE,
        Id::Card | Id::Speed | Id::HoursDone | Id::HoursTotal => CARD_BODY,
        Id::Date | Id::HolidayLine | Id::Clock => CLOCK,
        Id::TimelineTrack
        | Id::TimelineDone
        | Id::TimelineLunch
        | Id::TimelineLunchIcon
        | Id::TimelineTicks
        | Id::TimelineNow
        | Id::TimelineStart
        | Id::TimelineEnd => TIMELINE,
        Id::WishIcon
        | Id::WishName
        | Id::WishTarget
        | Id::WishTrack
        | Id::WishFill
        | Id::WishFlag
        | Id::WishSpark
        | Id::WishRemaining => WISH_ROW,
        Id::MonthLabel | Id::MonthInfo | Id::MonthTotal => MONTH,
        Id::HourlyIcon | Id::HourlyValue | Id::FooterSeparator | Id::DailyIcon | Id::DailyValue => FOOTER,
        _ => return None,
    })
}

/// How opaque a group is at a stop. The mini view's card is the window's own background: it never dims.
fn level(stop: Option<usize>, group: u8) -> f32 {
    match stop {
        Some(stop) if stop < LAST && !LIT[stop].contains(&group) && (group != CARD_BODY || stop > EXPAND) => DIM,
        _ => 1.0,
    }
}

pub(super) struct Guide {
    /// The user's own settings, set aside while the widget runs on the sample.
    real: Settings,
    /// The widget shows the sample: from the start until the settings page has covered the panel.
    sample: bool,
    /// Monotonic seconds when the sample clock read `SAMPLE_SECS`.
    origin: f64,
    /// The stop, `LAST` or `OVER`; the one before it; when it began; and how long a morph delays its start.
    stop: usize,
    from: Option<usize>,
    since: f64,
    wait: f64,
    /// When the card started to appear, and to leave.
    shown: f64,
    left: Option<f64>,
}

impl Guide {
    /// The tour is running: the card is up and only it and the lit toggle take clicks.
    pub fn touring(&self) -> bool {
        self.stop < OVER
    }
    fn enter(&mut self, stop: usize, at: f64, wait: f64) {
        (self.from, self.stop, self.since, self.wait) = (Some(self.stop), stop, at, wait);
    }
    fn duration(&self) -> f64 {
        TEMPO.max(self.wait + LEAD + ANIM[self.stop] + TAIL)
    }
    /// Seconds into `stop`'s animation, negative before it starts; None at any other stop.
    fn anim(&self, stop: usize, mono: f64) -> Option<f64> {
        (self.stop == stop).then_some(mono - self.since - self.wait - LEAD)
    }
}

/// One tween's eased ratio at `t` seconds, starting at `at` and lasting `length`.
fn run(name: &str, t: f64, at: f64, length: f64) -> f32 {
    ease(name).at(((t - at) / length).clamp(0.0, 1.0)) as f32
}

/// The wish row while the tour runs it ahead: how full the bar is, and how far the line under it has
/// gone over to "这个饼吃到了" (opacity and offset of the old line, then of the new one).
pub(super) struct WishShow {
    pub fill: f32,
    pub old: (f32, f32),
    pub new: (f32, f32),
}

impl Widget {
    /// Starts the first-run guide: the Shell calls it once, after [`Widget::set_holidays`], when there was
    /// no settings file. From here until the guide's settings page is saved or cancelled nothing is
    /// persisted, so quitting half-way brings the guide back.
    pub fn start_guide(&mut self, now: Now) {
        if self.view != View::Mini || self.change.is_some() || self.guide.is_some() {
            return;
        }
        let mut real = self.settings.clone();
        // The prefilled 本月已出勤: this month's scheduled workdays before today, holidays left out.
        salary::settle(&mut real, &self.holidays, whole_second(now.wall));
        self.ops.retain(|op| !matches!(op, WindowOp::SaveSettings(_)));
        self.settings = Settings {
            language: real.language,
            goal_name: real.language.text("tour.sample_wish").to_string(),
            goal_amount: 2500.0,
            // Half saved at 15:00: three hours of today on top of this.
            goal_started_at: Some(DateTime::new(2026, 11, 9, 10, 30, 0.0)),
            goal_saved: 1250.0 - 20000.0 / 24.0 * 3.0 / 7.0,
            last_open_date: Some(SAMPLE_DATE),
            attendance_month: Some(Date::new(2026, 11, 1)),
            attended_days: 7,
            topmost: real.topmost,
            ..Settings::default()
        };
        self.guide = Some(Guide {
            real,
            sample: true,
            origin: now.mono,
            stop: 0,
            from: None,
            since: now.mono,
            wait: 0.0,
            shown: now.mono,
            left: None,
        });
        self.resettle(self.sampled(now));
        self.sync_region();
    }

    /// True from [`Widget::start_guide`] until the guide's settings page is saved or cancelled.
    pub fn guiding(&self) -> bool {
        self.guide.is_some()
    }

    /// `now` as the model sees it: on the sample's clock while the tour runs.
    fn sampled(&self, now: Now) -> Now {
        match &self.guide {
            Some(guide) if guide.sample => Now {
                wall: DateTime {
                    date: SAMPLE_DATE,
                    secs: (SAMPLE_SECS + now.mono - guide.origin).min(86_399.0),
                },
                mono: now.mono,
            },
            _ => now,
        }
    }

    /// Every event starts here. Once the settings page has covered the panel the sample makes way for
    /// the user's own settings and the real clock.
    pub(super) fn enter(&mut self, now: Now) -> Now {
        let covered = self.change.is_none_or(|(start, _)| now.mono - start >= DURATION);
        if let Some(guide) = &mut self.guide
            && guide.sample
            && guide.stop == OVER
            && covered
        {
            guide.sample = false;
            self.settings = guide.real.clone();
            self.resettle(now);
        }
        self.sampled(now)
    }

    /// The money of other settings or another clock, simply there: no tween from the old amount.
    fn resettle(&mut self, now: Now) {
        self.snapshot = salary::compute_with(&self.settings, &self.holidays, whole_second(now.wall));
        let earned = self.snapshot.earned_today;
        self.tween = super::money::Tween {
            start: now.mono,
            from: earned,
            to: earned,
        };
        (self.whole, self.breath) = (earned.floor(), now.mono);
        self.advance(now);
    }

    /// The holidays arrived or changed while the sample runs: the prefilled attendance follows them.
    pub(super) fn guide_holidays(&mut self, now: Now) {
        if let Some(guide) = &mut self.guide
            && guide.sample
        {
            (guide.real.attendance_month, guide.real.last_open_date) = (None, None);
            salary::settle(&mut guide.real, &self.holidays, whole_second(now.wall));
        }
    }

    /// The tray flipped auto-start while the sample runs: the user's own settings take it.
    pub(super) fn guide_auto_start(&mut self) {
        if let Some(guide) = &mut self.guide {
            guide.real.auto_start = self.settings.auto_start;
        }
    }

    /// Called by every tick: moves on to the next stop when the current one is over.
    pub(super) fn guide_tick(&mut self, now: Now) {
        let Some(guide) = &mut self.guide else { return };
        while guide.stop < LAST && guide.stop != EXPAND && now.mono - guide.since >= guide.duration() {
            guide.enter(guide.stop + 1, guide.since + guide.duration(), 0.0);
        }
        if guide.left.is_some_and(|at| now.mono - at >= OUT.0) {
            guide.left = None;
        }
        let last_over = guide.stop == LAST && now.mono - guide.since >= LAST_TIME;
        self.guide_wish_egg();
        if last_over {
            self.guide_setup(now);
        }
        self.sync_region();
    }

    /// The wish stop borrows the wish egg for its flag and coins, 1.2 s into its animation.
    fn guide_wish_egg(&mut self) {
        if let Some(guide) = &self.guide
            && guide.stop == WISH
        {
            let at = guide.since + guide.wait + LEAD + 1.2;
            if self.eggs.wish != (at, true) {
                self.eggs.wish = (at, true);
                self.eggs.live = true;
            }
        }
    }

    /// The expand button was clicked at its stop: the tour goes on in the panel once the morph is over.
    pub(super) fn guide_expanded(&mut self, now: Now) {
        if let Some(guide) = &mut self.guide
            && guide.stop == EXPAND
            && self.view == View::Panel
        {
            guide.enter(EXPAND + 1, now.mono, DURATION);
        }
    }

    /// The tour is over or skipped: the card leaves and the settings page opens at its first step, on
    /// the user's own settings.
    pub(super) fn guide_setup(&mut self, now: Now) {
        let Some(guide) = &mut self.guide else { return };
        if !guide.touring() || self.change.is_some() {
            return;
        }
        guide.enter(OVER, now.mono, 0.0);
        guide.left = Some(now.mono);
        let real = guide.real.clone();
        self.eggs.wish.0 = f64::NEG_INFINITY;
        self.go(View::Settings, now);
        let mut page = settings::Page::new(real, now.mono);
        page.guide(now);
        self.page = Some(page);
    }

    /// The guide's settings page was saved or cancelled: the guide is over and saving works again.
    pub(super) fn guide_done(&mut self) {
        self.guide = None;
    }

    /// Whether a click on `id` counts. The tour takes only self.settings.language.text("tour.skip") and, at its stop, the expand button;
    /// the guided settings page cannot be left through the gear.
    pub(super) fn guide_allows(&self, id: Id) -> bool {
        match &self.guide {
            None => true,
            Some(guide) if guide.touring() => id == Id::GuideSkip || (id == Id::ExpandButton && guide.stop == EXPAND),
            Some(_) => id != Id::Gear,
        }
    }

    /// The tour's card needs the room above the window.
    pub(super) fn guide_room(&self) -> bool {
        self.guide
            .as_ref()
            .is_some_and(|guide| guide.touring() || guide.left.is_some())
    }

    /// The tour is running: frames are due all the time, and at full rate.
    pub(super) fn guide_live(&self) -> bool {
        self.guide_room()
    }

    /// The card's opacity and how far below its place it is; None when it is not there.
    fn guide_card_at(&self, mono: f64) -> Option<(f32, f32)> {
        let guide = self.guide.as_ref()?;
        if let Some(at) = guide.left {
            let e = run("power2.in", mono, at, OUT.0);
            return (e < 1.0).then_some((1.0 - e, OUT.1 * e));
        }
        let e = run("power2.out", mono, guide.shown, IN.0);
        guide.touring().then_some((e, IN.1 * (1.0 - e)))
    }

    fn skip_rect(&self) -> Rect {
        let width = self
            .measure
            .width(self.settings.language.text("tour.skip"), Font::Ui, 13.0, 400)
            + 24.0;
        Rect::new(CARD.right() - 12.0 - width, CARD.y + 12.0, width, 28.0)
    }

    /// For hit testing: self.settings.language.text("tour.skip"), once the card has arrived and while no view change runs.
    pub(super) fn guide_buttons(&self, mono: f64) -> Vec<(Id, Rect, bool)> {
        match (&self.guide, self.guide_card_at(mono)) {
            (Some(guide), Some((opacity, _))) if guide.left.is_none() && opacity >= 1.0 => {
                vec![(Id::GuideSkip, self.skip_rect(), self.change.is_none())]
            }
            _ => Vec::new(),
        }
    }

    /// Stop 1: the coin pops with every second's pay that floats off.
    pub(super) fn guide_coin(&self, mono: f64) -> f32 {
        match self.guide.as_ref().and_then(|guide| guide.anim(0, mono)) {
            Some(t) if t >= 0.0 => pop(t - t.floor().min(3.0), 1.2),
            _ => 1.0,
        }
    }

    /// Stop 2: the day so far replayed, as progress and countdown seconds.
    pub(super) fn guide_progress(&self, mono: f64) -> Option<(f64, f64)> {
        let t = self.guide.as_ref()?.anim(1, mono)?;
        (0.0..ANIM[1]).contains(&t).then(|| {
            let e = ease("power2.out").at(t / ANIM[1]);
            let day = f64::from(self.settings.work_end - self.settings.work_start);
            (
                self.snapshot.progress * e,
                day + (self.snapshot.countdown_secs - day) * e,
            )
        })
    }

    /// Stop 3: the toggle wears a green border until it is clicked.
    pub(super) fn guide_toggle(&self) -> bool {
        self.guide.as_ref().is_some_and(|guide| guide.stop == EXPAND)
    }

    /// Stop 5: the month total counts up from zero; `total` is where it really stands.
    pub(super) fn guide_month(&self, total: f64, mono: f64) -> Option<f64> {
        let t = self.guide.as_ref()?.anim(4, mono)?;
        (0.0..ANIM[4])
            .contains(&t)
            .then(|| total * ease("power2.out").at(t / ANIM[4]))
    }

    /// Stop 6: the bar runs ahead to full, the line changes, and both come back. `saved` is how full the
    /// bar really is.
    pub(super) fn guide_wish(&self, saved: f32, mono: f64) -> Option<WishShow> {
        let t = self.guide.as_ref()?.anim(WISH, mono)?;
        if !(0.0..ANIM[WISH]).contains(&t) {
            return None;
        }
        let fill = if t < 2.7 {
            mix(saved, 1.0, run("power2.inOut", t, 0.0, 1.2))
        } else {
            mix(1.0, saved, run("power2.out", t, 2.7, 0.6))
        };
        let old = if t < 2.8 {
            let e = run("power2.in", t, 1.2, ROLL.0);
            (1.0 - e, -ROLL.3 * e)
        } else {
            let e = run("power2.out", t, 2.8, 0.25);
            (e, -ROLL.3 * (1.0 - e))
        };
        let arrived = run("power2.out", t, 1.2 + ROLL.1, ROLL.2);
        let new = (
            arrived * (1.0 - run("power1.in", t, 2.7, 0.2)),
            ROLL.3 * (1.0 - arrived),
        );
        Some(WishShow { fill, old, new })
    }

    /// What the current stop draws over the view. `toggle` is the view toggle's box.
    pub(super) fn guide_fx(&self, list: &mut List, toggle: Rect, mono: f64) {
        let Some(guide) = &self.guide else { return };
        let ring = |list: &mut List, rect: Rect, radius: f32, alpha: f32| {
            list.push(
                Id::GuideFx,
                Kind::Border {
                    rect,
                    radius,
                    color: Color { a: alpha, ..GREEN },
                    width: 1.5,
                },
            );
        };
        if let Some(t) = guide.anim(0, mono) {
            // "+0.03" off the end of the amount, once a second, rising 18 and fading.
            let (int, dec) = self.today.positions(mono);
            let width = |text| self.measure.width(text, Font::Mono, MINI.int.0, 700);
            let x = MINI.amount.0 + width("0") * (int.len() + dec.len()) as f32 + width(".") + 4.0;
            let top = MINI.amount.1 - MINI.int.0 * 0.82;
            let text = format!("+{:.2}", self.snapshot.rate_per_second);
            for k in 0..4 {
                let u = t - f64::from(k);
                if !(0.0..0.9).contains(&u) {
                    continue;
                }
                let alpha = run("power1.out", u, 0.0, 0.15) * (1.0 - run("power1.in", u, 0.5, 0.4));
                list.text_as(
                    Id::GuideFx,
                    Font::Mono,
                    &text,
                    (x, top + mix(4.0, -14.0, run("power1.out", u, 0.0, 0.9))),
                    Align::Left,
                    (13.0, 600, 13.0 * 1.3),
                    Color::hex(0x8A5A2B, alpha),
                );
            }
        }
        if let Some(t) = guide.anim(EXPAND, mono).filter(|t| *t >= 0.0) {
            // Two ripples off the toggle, every 1.6 s.
            for at in [0.0, 0.4] {
                let u = t.rem_euclid(1.6) - at;
                if (0.0..1.1).contains(&u) {
                    let e = run("power2.out", u, 0.0, 1.1);
                    let (w, h) = (toggle.w * (1.0 + 0.22 * e), toggle.h * (1.0 + 0.7 * e));
                    let rect = Rect::new(toggle.x - (w - toggle.w) / 2.0, toggle.y - (h - toggle.h) / 2.0, w, h);
                    ring(list, rect, 9.0, 0.6 * (1.0 - e));
                }
            }
        }
        if let Some(t) = guide.anim(3, mono) {
            // Three ripples off the timeline's dot.
            let (x, y) = (self.timeline_x(self.snapshot.now.secs), TITLE_HEIGHT + 78.0);
            for at in [0.0, 0.5, 1.0] {
                let u = t - at;
                if (0.0..1.0).contains(&u) {
                    let e = run("power2.out", u, 0.0, 1.0);
                    let radius = 7.0 * mix(1.0, 2.6, e);
                    let rect = Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0);
                    ring(list, rect, radius, 0.7 * (1.0 - e));
                }
            }
        }
    }

    /// Dims what the current stop does not light. `items` is the view under the settings page.
    pub(super) fn guide_dim(&self, items: &mut [Item], mono: f64) {
        let Some(guide) = &self.guide else { return };
        if guide.stop == OVER && mono - guide.since >= DIM_TIME {
            return;
        }
        for item in items {
            let Some(group) = group(item.id) else { continue };
            // The card dims only once it has shrunk into its place in the panel.
            let wait = if group == CARD_BODY { guide.wait } else { 0.0 };
            let e = run("power1.out", mono, guide.since + wait, DIM_TIME);
            fade(
                &mut item.kind,
                mix(level(guide.from, group), level(Some(guide.stop), group), e),
            );
        }
    }

    /// The card above the window: one line, five dots, self.settings.language.text("tour.skip").
    pub(super) fn guide_card(&self, list: &mut List, now: Now) {
        let (Some(guide), Some((opacity, down))) = (&self.guide, self.guide_card_at(now.mono)) else {
            return;
        };
        let faded = |color: Color| Color {
            a: color.a * opacity,
            ..color
        };
        let card = Rect::new(CARD.x, CARD.y + down, CARD.w, CARD.h);
        // The shadow of the question card (`ask.rs`): plates that end at the window's top edge at rest.
        for (grow, alpha) in [(5.0, 0.025), (3.0, 0.035), (1.5, 0.05)] {
            list.fill(
                Id::Guide,
                Rect::new(
                    card.x - grow,
                    card.y - grow + 3.0 - down,
                    card.w + grow * 2.0,
                    card.h + grow * 2.0,
                ),
                14.0 + grow,
                faded(Color::rgba(0, 0, 0, alpha)),
            );
        }
        list.fill(Id::Guide, card, 14.0, faded(Color::hex(0xFFFDFA, 1.0)));
        list.push(
            Id::Guide,
            Kind::Border {
                rect: card,
                radius: 14.0,
                color: faded(Color::rgba(0, 0, 0, 0.10)),
                width: 1.0,
            },
        );
        // The line: the last stop's leaves upwards while this one's arrives from below.
        let stop = guide.stop.min(LAST);
        let t = now.mono - guide.since;
        let mut line = |text: &str, alpha: f32, shift: f32| {
            list.text(
                Id::Guide,
                text,
                (card.x + 14.0, card.y + shift),
                Align::Left,
                (13.0, 600, card.h),
                faded(Color { a: alpha, ..INK }),
            );
        };
        match guide
            .from
            .filter(|&from| from != stop && from < LAST && guide.stop < OVER)
        {
            Some(from) if t < ROLL.1 + ROLL.2 => {
                let (gone, arrived) = (run("power2.in", t, 0.0, ROLL.0), run("power2.out", t, ROLL.1, ROLL.2));
                if gone < 1.0 {
                    line(self.settings.language.text(TEXTS[from]), 1.0 - gone, -ROLL.3 * gone);
                }
                line(
                    self.settings.language.text(TEXTS[stop]),
                    arrived,
                    ROLL.3 * (1.0 - arrived),
                );
            }
            _ => line(self.settings.language.text(TEXTS[stop]), 1.0, 0.0),
        }
        // Five dots, 74 in from the right. The current one is a bar that fills as its stop runs out;
        // the timeline and the month total fill half of theirs each.
        let (current, part) = match guide.stop {
            stop if stop >= LAST => (5, 0.0),
            EXPAND => (DOTS[EXPAND], 0.0),
            stop => {
                let part = (t / guide.duration()).clamp(0.0, 1.0) as f32;
                let shared = match stop {
                    3 => part / 2.0,
                    4 => 0.5 + part / 2.0,
                    _ => part,
                };
                (DOTS[stop], shared)
            }
        };
        let mut x = card.right() - 74.0 - 54.0;
        for dot in 0..5 {
            let width = if dot == current { 18.0 } else { 5.0 };
            let rect = Rect::new(x, card.y + 23.0, width, 5.0);
            let color = if dot < current {
                GREEN
            } else {
                Color::rgba(0, 0, 0, 0.14)
            };
            list.fill(Id::Guide, rect, 2.5, faded(color));
            if dot == current && part > 0.0 {
                let done = width * part;
                list.fill(
                    Id::Guide,
                    Rect::new(x, rect.y, done, 5.0),
                    2.5f32.min(done / 2.0),
                    faded(GREEN),
                );
            }
            x += width + 4.0;
        }
        let skip = self.skip_rect();
        let lit = self.hover.is_some_and(|(x, y)| skip.contains(x, y + self.height(now)));
        let skip = Rect::new(skip.x, skip.y + down, skip.w, skip.h);
        list.fill(
            Id::GuideSkip,
            skip,
            8.0,
            faded(Color::rgba(0, 0, 0, if lit { 0.06 } else { 0.0 })),
        );
        list.text(
            Id::GuideSkip,
            self.settings.language.text("tour.skip"),
            (skip.x + skip.w / 2.0, skip.y),
            Align::Center,
            (13.0, 400, skip.h),
            faded(Color::hex(0x3A3A3A, 1.0)),
        );
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::DIM;
    use crate::platform;
    use crate::salary::{Date, DateTime, Holidays, Settings};
    use crate::scene::{Color, Field, Font, Id, Kind, TextMeasure};
    use crate::widget::{Key, Now, Pointer, View, Widget, WindowOp};

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    /// Tuesday 2026-10-13, `mono` seconds after 10:00. The national holiday took the 1st to the 7th.
    fn at(mono: f64) -> Now {
        Now {
            wall: DateTime::new(2026, 10, 13, 10, 0, mono),
            mono,
        }
    }

    fn first_run() -> Widget {
        let mut w = Widget::new(Settings::default(), Box::new(Half), at(0.0));
        let mut holidays = Holidays::default();
        for day in 1..=7 {
            holidays.set(Date::new(2026, 10, day), Some("国庆".to_string()));
        }
        w.set_holidays(holidays, at(0.0));
        w.start_guide(at(0.0));
        w
    }

    /// Ticks through every quarter second of `from..=to`.
    fn run(w: &mut Widget, from: f64, to: f64) {
        let mut step = (from * 4.0).round() as i32;
        while f64::from(step) / 4.0 <= to {
            w.tick(at(f64::from(step) / 4.0));
            step += 1;
        }
    }

    fn click(w: &mut Widget, id: Id, t: f64) {
        let rect = w.scene(at(t)).rect(id).unwrap();
        w.pointer(Pointer::Down, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, at(t));
        w.pointer(Pointer::Up, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, at(t));
    }

    /// The texts of one element, in paint order.
    fn texts(w: &Widget, id: Id, t: f64) -> Vec<String> {
        w.scene(at(t))
            .find(id)
            .filter_map(|item| match &item.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn alpha(w: &Widget, id: Id, t: f64) -> f32 {
        w.scene(at(t))
            .find(id)
            .find_map(|item| match item.kind {
                Kind::Text { color, .. } | Kind::Fill { color, .. } => Some(color.a),
                _ => None,
            })
            .unwrap()
    }

    fn saved(w: &mut Widget) -> Vec<Settings> {
        w.take_ops()
            .into_iter()
            .filter_map(|op| match op {
                WindowOp::SaveSettings(settings) => Some(settings),
                _ => None,
            })
            .collect()
    }

    /// Skips the tour and waits until the settings page is in and on the user's own settings.
    fn skipped() -> Widget {
        let mut w = first_run();
        run(&mut w, 0.0, 1.0);
        click(&mut w, Id::GuideSkip, 1.0);
        run(&mut w, 1.0, 2.0);
        w
    }

    #[test]
    fn only_a_missing_settings_file_is_a_first_run() {
        let dir = std::env::temp_dir().join(format!("niuma-first-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let _ = std::fs::remove_file(&file);
        assert!(platform::first_run(&dir));
        // A file that cannot be read as settings falls back to the defaults, but it is no first run.
        std::fs::write(&file, "{").unwrap();
        assert!(!platform::first_run(&dir));
        platform::save_settings(&dir, &Settings::default()).unwrap();
        assert!(!platform::first_run(&dir));
        std::fs::remove_dir_all(&dir).unwrap();

        // The widget only guides when told to, and only from the mini view it starts in.
        let mut w = Widget::new(Settings::default(), Box::new(Half), at(0.0));
        assert!(!w.guiding());
        w.start_guide(at(0.0));
        assert!(w.guiding());
        let expanded = Settings {
            is_expanded: true,
            ..Settings::default()
        };
        let mut w = Widget::new(expanded, Box::new(Half), at(0.0));
        w.start_guide(at(0.0));
        assert!(!w.guiding());
    }

    #[test]
    fn the_tour_walks_its_stops_and_waits_for_the_expand_click() {
        let mut w = first_run();
        let line = |w: &Widget, t: f64| texts(w, Id::Guide, t).pop().unwrap();
        run(&mut w, 0.0, 1.0);
        // The sample, not the user's settings: a half-saved wish on a Wednesday afternoon.
        assert_eq!(w.settings().goal_name, "颈椎按摩仪");
        assert_eq!(line(&w, 1.0), "今天的窝囊费");
        // Only the amount is lit.
        assert_eq!(alpha(&w, Id::AmountInt, 1.0), 1.0);
        assert_eq!(alpha(&w, Id::Percent, 1.0), DIM);
        assert_eq!(alpha(&w, Id::AppName, 1.0), DIM);
        run(&mut w, 1.0, 6.0);
        assert_eq!(line(&w, 6.0), "还得熬这么久");
        assert_eq!(alpha(&w, Id::Percent, 6.0), 1.0);
        // The third stop stays until the click, and nothing else takes one.
        run(&mut w, 6.0, 30.0);
        assert_eq!(line(&w, 30.0), "点一下「展开」");
        for id in [Id::Gear, Id::Close, Id::Pin] {
            click(&mut w, id, 30.0);
        }
        assert_eq!(w.view(), View::Mini);
        assert!(!w.take_ops().contains(&WindowOp::Hide));
        click(&mut w, Id::ExpandButton, 30.0);
        assert_eq!(w.view(), View::Panel);
        // The panel's stops follow by themselves: 3.5 s, 3.5 s, 4.25 s, then the last line for 1.4 s.
        run(&mut w, 30.0, 31.0);
        assert_eq!(line(&w, 31.0), "今天熬到哪了");
        assert_eq!(alpha(&w, Id::TimelineStart, 31.0), 1.0);
        run(&mut w, 31.0, 34.5);
        assert_eq!(line(&w, 34.5), "这个月的窝囊费");
        run(&mut w, 34.5, 38.0);
        assert_eq!(line(&w, 38.0), "给自己画个饼");
        assert_eq!(alpha(&w, Id::WishTarget, 38.0), 1.0);
        assert_eq!(alpha(&w, Id::MonthLabel, 38.0), DIM);
        run(&mut w, 38.0, 42.0);
        assert_eq!(line(&w, 42.0), "该填你的了");
        assert_eq!(alpha(&w, Id::MonthLabel, 42.0), 1.0);
        // Then the settings page, lit at its first step, on the user's own settings.
        run(&mut w, 42.0, 44.0);
        assert_eq!(w.view(), View::Settings);
        assert_eq!(w.settings().goal_name, "");
        assert_eq!(texts(&w, Id::SettingsGuide, 44.0)[..2], ["每月多少窝囊费", "1/4"]);
        assert_eq!(texts(&w, Id::SaveButton, 44.0), ["下一步"]);
        assert!(texts(&w, Id::Guide, 44.0).is_empty());
        // Nothing was saved on the way.
        assert!(saved(&mut w).is_empty());
    }

    #[test]
    fn the_tour_draws_at_full_rate() {
        let mut w = first_run();
        run(&mut w, 0.0, 1.0);
        assert!(w.animating(at(1.0)));
        assert!(!w.ambient(at(1.0)));
        // Still so while it waits for the click.
        run(&mut w, 1.0, 20.0);
        assert!(w.animating(at(20.0)) && !w.ambient(at(20.0)));
    }

    #[test]
    fn only_the_lit_step_takes_clicks_and_the_last_step_saves() {
        let mut w = skipped();
        let chip = |w: &Widget| {
            w.scene(at(2.0))
                .find(Id::WeekdayChip(5))
                .find_map(|item| match item.kind {
                    Kind::Fill { color, .. } => Some(Color { a: 1.0, ..color }),
                    _ => None,
                })
                .unwrap()
        };
        let in_field = |w: &Widget, field| {
            let (caret, rect) = (
                w.caret_rect(at(2.0)).unwrap(),
                w.scene(at(2.0)).rect(Id::Field(field)).unwrap(),
            );
            rect.contains(caret.x, caret.y)
        };
        // Step 1: the caret waits in the salary. Saturday's chip and the times do not answer; nor does the gear.
        let off = chip(&w);
        click(&mut w, Id::WeekdayChip(5), 2.0);
        click(&mut w, Id::Field(Field::WorkStart), 2.0);
        click(&mut w, Id::Gear, 2.0);
        assert_eq!(chip(&w), off);
        assert_eq!(w.view(), View::Settings);
        click(&mut w, Id::Field(Field::MonthlySalary), 2.0);
        assert!(in_field(&w, Field::MonthlySalary));
        w.key(Key::SelectAll, at(2.0));
        w.text("30000", at(2.0));
        // A wrong value keeps the step.
        click(&mut w, Id::Field(Field::AttendedDays), 2.0);
        w.key(Key::SelectAll, at(2.0));
        w.text("40", at(2.0));
        click(&mut w, Id::SaveButton, 2.0);
        assert_eq!(texts(&w, Id::SettingsError, 2.0), ["出勤天数填 0 到 31"]);
        click(&mut w, Id::Field(Field::AttendedDays), 2.0);
        w.key(Key::SelectAll, at(2.0));
        w.text("5", at(2.0));
        click(&mut w, Id::SaveButton, 2.0);
        run(&mut w, 2.0, 3.0);
        // Step 2: the times answer now, the salary no longer does.
        assert_eq!(texts(&w, Id::SettingsGuide, 3.0)[..2], ["几点上工，几点放人", "2/4"]);
        assert!(in_field(&w, Field::WorkStart));
        click(&mut w, Id::Field(Field::MonthlySalary), 3.0);
        assert!(w.caret_rect(at(3.0)).is_none());
        click(&mut w, Id::SaveButton, 3.0);
        run(&mut w, 3.0, 4.0);
        // Step 3: Saturday's chip turns on.
        click(&mut w, Id::WeekdayChip(5), 4.0);
        assert_ne!(chip(&w), off);
        click(&mut w, Id::SaveButton, 4.0);
        run(&mut w, 4.0, 5.0);
        // Step 4 saves. The wish may stay empty.
        assert_eq!(texts(&w, Id::SaveButton, 5.0), ["保存"]);
        assert!(saved(&mut w).is_empty());
        click(&mut w, Id::SaveButton, 5.0);
        let settings = saved(&mut w).pop().unwrap();
        assert_eq!(
            (settings.monthly_salary, settings.attended_days, settings.work_days[6]),
            (30000.0, 5, true)
        );
        assert_eq!(settings.goal_name, "");
        assert!(!w.guiding());
        assert_eq!(w.view(), View::Mini);
    }

    #[test]
    fn cancelling_writes_the_defaults_with_the_prefilled_attendance() {
        let mut w = skipped();
        // The 8th, the 9th and the 12th: the scheduled days before today that were no holiday.
        assert_eq!(texts(&w, Id::Field(Field::AttendedDays), 2.0)[0], "3");
        // Nothing is written before the guide ends, not even a move of the window.
        w.moved(100.0, 100.0, at(2.0));
        assert!(saved(&mut w).is_empty());
        click(&mut w, Id::CancelButton, 2.0);
        let settings = saved(&mut w).pop().unwrap();
        assert_eq!(
            settings,
            Settings {
                attended_days: 3,
                attendance_month: Some(Date::new(2026, 10, 1)),
                last_open_date: Some(Date::new(2026, 10, 13)),
                panel_left: 100.0,
                panel_top: 100.0,
                mini_left: 100.0,
                mini_top: 404.0,
                ..Settings::default()
            }
        );
        assert!(!w.guiding());
        assert_eq!(w.view(), View::Mini);
        // From here on it is the plain widget: the gear opens the whole page, with nothing dimmed.
        run(&mut w, 2.0, 3.0);
        click(&mut w, Id::Gear, 3.0);
        run(&mut w, 3.0, 4.0);
        assert!(texts(&w, Id::SettingsGuide, 4.0).is_empty());
        assert_eq!(texts(&w, Id::SaveButton, 4.0), ["保存"]);
        // Row 7 shares 大小周's row and hairline on the plain page; the language row is the last with its own.
        assert_eq!(alpha(&w, Id::SettingsRow(9), 4.0), 0.07);
    }
}
