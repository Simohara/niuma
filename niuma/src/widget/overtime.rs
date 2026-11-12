//! Overtime, the day's changes and the unpaid state (ticket 31), as picked on `spike/proto-overtime`:
//! the status chip bounces and a one-row card grows out of it above the window ("still working?",
//! tomorrow's make-up day), a click on the chip brings the same card with what can be changed today, and
//! unpaid work turns the card dark. The rules are `salary`'s; this file keeps what only the interface
//! knows (what was asked today, whether the window was showing) and draws.

use super::{GREEN, INK, List, MUTED, Now, WHITE, Widget, ease, fade, mix, nudge, status, whole_second};
use crate::salary::{self, Date, DateTime, DayChangeKind, Pay, Prompt, PromptContext, WorkState};
use crate::scene::{Align, Color, Font, Icon, Id, Kind, Rect};

/// The card, where the single-day question about missed workdays sits: 8 above the window.
const CARD: Rect = Rect::new(22.0, -60.0, 316.0, 52.0);
const RADIUS: f32 = 14.0;
/// The chip bounces like the end-of-work egg; the card starts this long after it.
pub(super) const BOUNCE: f32 = 1.18;
const DELAY: f64 = 0.15;
/// In: from 12 below, 0.7 times and clear, on back.out(1.7). Out: 6 down, to 0.9 times and clear, on power2.in.
const IN: f64 = 0.38;
const OUT: f64 = 0.16;
/// A card that came by itself leaves after this long; the pointer over it stops the clock.
const STAY: f64 = 12.0;
/// A row trades places with another: out 8 to the left, then each item in from 10 to the right, staggered.
const SWAP: (f64, f64, f64) = (0.12, 0.2, 0.025);
const TIERS: [Pay; 6] = [Pay::X1, Pay::X1_25, Pay::X1_35, Pay::X1_5, Pay::X2, Pay::X3];
const SOFT: Color = Color::hex(0x3A3A3A, 1.0);

/// The unpaid look. Enter: the card darkens over 1.2 s, the new content fades in from 0.7 s, then the chip
/// lands from 1.5 times and everything under the title bar shakes. Leave: 0.6 s back.
const ENTER: f64 = 1.2;
const LEAVE: f64 = 0.6;
const SLAM: f64 = 0.35;
const SHAKE: (f64, f64, [f32; 6]) = (ENTER + 0.08, 0.3, [0.0, -3.0, 3.0, -2.0, 2.0, 0.0]);
/// Every 8 s the amount twitches.
const FIT: (f64, f64, [f32; 7]) = (8.0, 0.4, [0.0, -2.5, 2.5, -2.0, 2.0, -1.0, 0.0]);
pub(super) const DARK: Color = Color::hex(0x2B2B2B, 1.0);
pub(super) const RED: Color = Color::hex(0xA02C26, 1.0);
pub(super) const BROWN: Color = Color::hex(0x7A5518, 1.0);
pub(super) const GOLD: Color = Color::hex(0xECC66E, 1.0);

#[derive(Clone, Copy, PartialEq)]
enum Topic {
    /// "还在搬砖？"
    Still,
    /// "明天调休，得上吗"
    MakeUp,
    /// A click on the chip: what can be changed today.
    Actions,
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Main,
    /// A back arrow and the six multipliers.
    Tiers,
    /// Unpaid and the six multipliers, for the pay of what is running.
    Change,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Off,
    Pay(Pay),
    Open(Row),
    Rest,
    Leave,
    Undo,
    MakeUp(bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    Solid,
    /// The small solid block after the remembered multiplier: opens the tiers.
    Arrow,
    Tier(bool),
    Back,
}

#[derive(Clone)]
struct Button {
    act: Act,
    label: String,
    style: Style,
}

#[derive(Clone)]
struct Card {
    topic: Topic,
    /// The question, or the status name on a card the chip brought.
    lead: String,
    main: Vec<Button>,
    /// The pay remembered for this kind of day, and the pay of what is running: the lit tier.
    memory: Option<Pay>,
    current: Option<Pay>,
    /// When it starts to appear, in monotonic seconds.
    since: f64,
    row: Row,
    /// The row changed: when, and from which.
    swapped: Option<(f64, Row)>,
    /// How much of `STAY` has run, as of `clock`.
    elapsed: f64,
    clock: f64,
}

pub(super) struct Over {
    card: Option<Card>,
    /// The card on its way out, and since when.
    left: Option<(f64, Card)>,
    /// When the chip last bounced.
    bounce: f64,
    /// The day the next three are about.
    day: Option<Date>,
    asked: bool,
    make_up_asked: bool,
    /// The window was showing at the moment work ended that day.
    visible_at_end: Option<Date>,
    /// A lock or sleep stopped an overtime segment; and the user is back from it (R9d).
    stopped: bool,
    unlocked: bool,
    /// When the program started.
    opened: DateTime,
    /// The state changed: time to look whether a question is due.
    check: bool,
    /// The last switch of the unpaid look: when, and into it or out of it.
    anger: (f64, bool),
    /// When the amount last twitched.
    fit: f64,
    /// True while the card or the unpaid look moves.
    pub live: bool,
}

impl Over {
    pub fn new(opened: DateTime, unpaid: bool) -> Over {
        Over {
            card: None,
            left: None,
            bounce: f64::NEG_INFINITY,
            day: None,
            asked: false,
            make_up_asked: false,
            visible_at_end: None,
            stopped: false,
            unlocked: false,
            opened,
            check: true,
            anger: (f64::NEG_INFINITY, unpaid),
            fit: f64::NEG_INFINITY,
            live: false,
        }
    }

    /// The card takes the room above the window.
    pub fn room(&self) -> bool {
        self.card.is_some() || self.left.is_some()
    }
}

/// Linear keyframes spread evenly over `total` seconds; 0 outside.
fn keys(t: f64, total: f64, xs: &[f32]) -> f32 {
    if !(0.0..total).contains(&t) {
        return 0.0;
    }
    let at = t / total * (xs.len() - 1) as f64;
    let i = at as usize;
    mix(xs[i], xs[i + 1], (at - i as f64) as f32)
}

fn run(name: &str, t: f64, length: f64) -> f32 {
    ease(name).at((t / length).clamp(0.0, 1.0)) as f32
}

impl Widget {
    /// The running overtime segment: how long it has run as of the snapshot, and its pay.
    pub(super) fn segment(&self) -> Option<(f64, Pay)> {
        let s = &self.snapshot;
        let segment = self.settings.overtime.filter(|o| o.date == s.now.date && s.overtime)?;
        Some(((s.now.secs - segment.start).max(0.0), segment.pay))
    }

    /// What today's overtime has made so far: the closed segments and the running one.
    pub(super) fn overtime_extra(&self) -> f64 {
        let s = &self.snapshot;
        let closed = if self.settings.today_date == Some(s.now.date) {
            self.settings.today_extra
        } else {
            0.0
        };
        closed
            + self
                .segment()
                .map_or(0.0, |(secs, pay)| secs / 3600.0 * s.hourly_rate * pay.multiplier())
    }

    /// "1 小时 12 分".
    pub(super) fn duration(&self, secs: f64) -> String {
        let minutes = (secs / 60.0).floor().max(0.0) as u64;
        self.settings.language.format(
            "dur.hm",
            &[("h", (minutes / 60).to_string()), ("m", (minutes % 60).to_string())],
        )
    }

    fn open_since_before_end(&self) -> bool {
        let (opened, today) = (self.over.opened, self.snapshot.now.date);
        opened.date < today || (opened.date == today && opened.secs < f64::from(self.settings.work_end))
    }

    /// A new wall-clock second has been computed; `before` is the last one's time.
    pub(super) fn over_second(&mut self, before: DateTime) {
        let s = self.snapshot;
        let end = f64::from(self.settings.work_end);
        if before.date == s.now.date && before.secs < end && s.now.secs >= end && !self.eggs.hidden {
            self.over.visible_at_end = Some(s.now.date);
        }
    }

    /// The snapshot is new: the unpaid look follows it, and a question may be due.
    pub(super) fn over_recomputed(&mut self, now: Now) {
        let s = self.snapshot;
        if s.unpaid != self.over.anger.1 {
            self.over.anger = (now.mono, s.unpaid);
        } else if s.unpaid && now.mono - self.over.fit.max(self.over.anger.0) >= FIT.0 {
            self.over.fit = now.mono;
        }
        self.over.check = true;
    }

    /// Adds the time since the last call to the card's stay, unless the pointer rests on it.
    pub(super) fn over_clock(&mut self, mono: f64) {
        let held = self.over_hovered();
        if let Some(card) = &mut self.over.card {
            if !held {
                card.elapsed += (mono - card.clock).max(0.0);
            }
            card.clock = card.clock.max(mono);
        }
    }

    fn over_hovered(&self) -> bool {
        // `hover` counts y from the window's bottom edge; the card hangs from its top.
        self.hover.is_some_and(|(x, y)| {
            let top = y + super::Blend(super::rest(self.view, self.origin).frame).num(|s| s.height);
            CARD.contains(x, top)
        })
    }

    /// Called by every tick, before the question about missed days.
    pub(super) fn over_tick(&mut self, now: Now) {
        self.over_clock(now.mono);
        let today = self.snapshot.now.date;
        if self.over.day != Some(today) {
            self.over.day = Some(today);
            (self.over.asked, self.over.make_up_asked, self.over.unlocked) = (false, false, false);
        }
        if self.over.left.as_ref().is_some_and(|(at, _)| now.mono - at >= OUT) {
            self.over.left = None;
        }
        // Unanswered: it leaves by itself, which means "not working".
        if self
            .over
            .card
            .as_ref()
            .is_some_and(|card| card.topic != Topic::Actions && card.row == Row::Main && card.elapsed >= STAY)
        {
            self.over_dismiss(now.mono);
        }
        // One card at a time, the missed days first; nothing during the first-run guide or in the tray.
        let free = !self.over.room()
            && self.guide.is_none()
            && self.snapshot.pending_days == 0
            && !self.ask_room()
            && !self.eggs.hidden;
        if self.over.check && free {
            self.over.check = false;
            let ctx = PromptContext {
                window_visible: true,
                open_since_before_end: self.open_since_before_end(),
                visible_at_end: self.over.visible_at_end == Some(today),
                asked_today: self.over.asked,
                make_up_asked: self.over.make_up_asked,
                unlocked_after_stop: self.over.unlocked,
            };
            match salary::prompt(&self.settings, &self.holidays, self.snapshot.now, ctx) {
                Prompt::None => {}
                Prompt::StillWorking => {
                    (self.over.asked, self.over.unlocked) = (true, false);
                    self.over_open(Topic::Still, now.mono);
                }
                Prompt::MakeUp => {
                    self.over.make_up_asked = true;
                    self.over_open(Topic::MakeUp, now.mono);
                }
            }
        }
        let t = now.mono - self.over.anger.0;
        let angry = t < if self.over.anger.1 { SHAKE.0 + SHAKE.1 } else { LEAVE } || now.mono - self.over.fit < FIT.1;
        let card = self.over.card.as_ref().is_some_and(|card| {
            card.topic != Topic::Actions
                || now.mono - card.since < IN
                || card
                    .swapped
                    .is_some_and(|(at, _)| now.mono - at < SWAP.0 + SWAP.1 + 7.0 * SWAP.2)
        });
        self.over.live = angry || card || self.over.left.is_some();
    }

    /// Builds the card for `topic` from the state as it is and lets it appear.
    fn over_open(&mut self, topic: Topic, mono: f64) {
        let language = self.settings.language;
        let s = &self.snapshot;
        let button = |act, id: &str, style| Button {
            act,
            label: language.text(id).to_string(),
            style,
        };
        let plain = |act, id| button(act, id, Style::Plain);
        let off = plain(Act::Off, "ot.off");
        let unpaid = plain(Act::Pay(Pay::Unpaid), "ot.unpaid");
        let paid = plain(Act::Open(Row::Tiers), "ot.paid");
        let memory = if s.is_workday {
            self.settings.last_overtime_pay
        } else {
            self.settings.last_rest_day_pay
        };
        let change = self.settings.day_changes.get(&s.now.date).copied();
        let current = self.segment().map(|(_, pay)| pay).or(match change.map(|c| c.kind) {
            Some(DayChangeKind::Work(pay)) => Some(pay),
            _ => None,
        });
        let (lead, main) = match topic {
            // The remembered pay comes first and solid (R13).
            Topic::Still => (
                language.text("ot.ask").to_string(),
                match memory {
                    None => vec![off, unpaid, paid],
                    Some(Pay::Unpaid) => vec![
                        Button {
                            style: Style::Solid,
                            ..unpaid
                        },
                        off,
                        paid,
                    ],
                    Some(pay) => vec![
                        Button {
                            act: Act::Pay(pay),
                            label: language.format("ot.paid_last", &[("m", pay.multiplier().to_string())]),
                            style: Style::Solid,
                        },
                        button(Act::Open(Row::Tiers), "ot.paid", Style::Arrow),
                        off,
                        unpaid,
                    ],
                },
            ),
            Topic::MakeUp => (
                language.text("swap.ask").to_string(),
                vec![
                    plain(Act::MakeUp(false), "swap.no"),
                    button(Act::MakeUp(true), "swap.yes", Style::Solid),
                ],
            ),
            // R24's table.
            Topic::Actions => {
                let undo = plain(Act::Undo, "act.restore");
                let rest = plain(Act::Rest, "act.rest_today");
                let leave = plain(Act::Leave, "act.leave_now");
                let pay = plain(Act::Open(Row::Change), "act.change_pay");
                let at_work = matches!(s.state, WorkState::Working | WorkState::LunchBreak);
                let main = if s.overtime {
                    vec![off, pay]
                } else {
                    match change.map(|c| (c.kind, c.off_at.is_some())) {
                        Some((DayChangeKind::Rest, _)) => vec![undo],
                        Some((DayChangeKind::Work(_), false)) if s.state == WorkState::BeforeWork => vec![pay, undo],
                        Some((DayChangeKind::Work(_), false)) if at_work => vec![leave, pay, undo],
                        Some(_) => vec![unpaid, paid, undo],
                        None if s.is_workday && s.state == WorkState::BeforeWork => vec![rest],
                        None if at_work => vec![rest, leave],
                        None => vec![unpaid, paid],
                    }
                };
                (status(language, s).0.to_string(), main)
            }
        };
        let auto = topic != Topic::Actions;
        if auto {
            self.over.bounce = mono;
        }
        let since = if auto { mono + DELAY } else { mono };
        self.over.left = None;
        self.over.card = Some(Card {
            topic,
            lead,
            main,
            memory,
            current,
            since,
            row: Row::Main,
            swapped: None,
            elapsed: 0.0,
            clock: since,
        });
        self.over.live = true;
        self.sync_region();
    }

    pub(super) fn over_dismiss(&mut self, mono: f64) {
        if let Some(card) = self.over.card.take() {
            // A card that had not appeared yet has nothing to take back.
            if mono >= card.since {
                self.over.left = Some((mono, card));
                self.over.live = true;
            }
        }
    }

    /// The window went to the tray: the card goes with it.
    pub(super) fn over_hidden(&mut self) {
        (self.over.card, self.over.left) = (None, None);
    }

    /// A press that landed on `hit`: outside the card it sends away a card the chip brought, and one
    /// whose tiers are open (that one no longer leaves by itself).
    pub(super) fn over_outside(&mut self, hit: Option<Id>, x: f32, y: f32, mono: f64) {
        let stays = matches!(hit, Some(Id::Chip | Id::OverButton(_))) || CARD.contains(x, y);
        if !stays
            && self
                .over
                .card
                .as_ref()
                .is_some_and(|card| card.topic == Topic::Actions || card.row != Row::Main)
        {
            self.over_dismiss(mono);
        }
    }

    /// The scale of the chip, given its end-of-work `pop`: the bounce before a question is the same
    /// move, so the two do not add up; the landing that ends the way into the unpaid look does.
    pub(super) fn over_chip(&self, pop: f32, mono: f64) -> f32 {
        let t = mono - self.over.anger.0 - ENTER;
        let slam = if self.over.anger.1 && (0.0..SLAM).contains(&t) {
            mix(1.5, 1.0, run("back.out(2.5)", t, SLAM))
        } else {
            1.0
        };
        super::eggs::pop(mono - self.over.bounce, BOUNCE).max(pop) * slam
    }

    /// The unpaid look at `mono`: how dark the card is (0 to 1), how much of the content shows, how far
    /// everything under the title bar is shaken sideways, and how far the amount is.
    pub(super) fn anger(&self, mono: f64) -> (f32, f32, f32, f32) {
        let t = mono - self.over.anger.0;
        if self.over.anger.1 {
            (
                run("power1.in", t, ENTER),
                run("power2.out", t - 0.7, 0.5),
                keys(t - SHAKE.0, SHAKE.1, &SHAKE.2),
                keys(mono - self.over.fit, FIT.1, &FIT.2),
            )
        } else {
            (1.0 - run("power1.out", t, LEAVE), run("power2.out", t, 0.4), 0.0, 0.0)
        }
    }

    /// The three figures in the lower half of the panel's dark card.
    pub(super) fn unpaid_figures(&self, list: &mut List, card: Rect, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let s = &self.snapshot;
        let line = Color::rgba(255, 255, 255, 0.14 * alpha);
        list.fill(
            Id::Unpaid,
            Rect::new(card.x + 16.0, card.y + 80.0, card.w - 32.0, 1.0),
            0.0,
            line,
        );
        let cell = (card.w - 32.0) / 3.0;
        let language = self.settings.language;
        for (i, (label, value, font, color)) in [
            ("angry.today", self.duration(s.unpaid_secs_today), Font::Ui, WHITE),
            (
                "angry.given",
                format!("¥{:.2}", s.unpaid_money_today),
                Font::Mono,
                Color::hex(0xFF9A8F, 1.0),
            ),
            ("angry.month", self.duration(s.month_unpaid_secs), Font::Ui, WHITE),
        ]
        .into_iter()
        .enumerate()
        {
            let mut x = card.x + 16.0 + cell * i as f32;
            if i > 0 {
                list.fill(Id::Unpaid, Rect::new(x, card.y + 89.0, 1.0, 31.0), 0.0, line);
                x += 10.0;
            }
            list.text(
                Id::Unpaid,
                language.text(label),
                (x, card.y + 89.0),
                Align::Left,
                (10.5, 400, 13.0),
                Color::rgba(255, 255, 255, 0.6 * alpha),
            );
            list.text_as(
                Id::Unpaid,
                font,
                &value,
                (x, card.y + 102.0),
                Align::Left,
                (12.5, 500, 18.0),
                Color { a: alpha, ..color },
            );
        }
    }

    /// The mini view's share of the figures: two lines where the percentage was.
    pub(super) fn unpaid_lines(&self, list: &mut List, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let s = &self.snapshot;
        let language = self.settings.language;
        for (i, (text, color)) in [
            (
                format!("{} ¥{:.2}", language.text("angry.given"), s.unpaid_money_today),
                Color::hex(0xB93832, alpha),
            ),
            (
                format!(
                    "{} {}",
                    language.text("angry.month"),
                    self.duration(s.month_unpaid_secs)
                ),
                Color { a: alpha, ..MUTED },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            list.text(
                Id::Unpaid,
                &text,
                (super::RIGHT, 76.0 + 16.0 * i as f32),
                Align::Right,
                (11.5, 400, 16.0),
                color,
            );
        }
    }

    /// What `row` of `card` holds, left to right.
    fn over_row(&self, card: &Card, row: Row) -> Vec<Button> {
        let tier = |pay: Pay, lit: Option<Pay>| Button {
            act: Act::Pay(pay),
            label: if pay == Pay::Unpaid {
                self.settings.language.text("ot.unpaid").to_string()
            } else {
                format!("×{}", pay.multiplier())
            },
            style: Style::Tier(lit == Some(pay)),
        };
        match row {
            Row::Main => card.main.clone(),
            Row::Tiers => std::iter::once(Button {
                act: Act::Open(Row::Main),
                label: String::new(),
                style: Style::Back,
            })
            .chain(TIERS.map(|pay| tier(pay, card.memory)))
            .collect(),
            // shortcut: no room for a back arrow beside seven tiers; a click elsewhere closes the card.
            Row::Change => std::iter::once(Pay::Unpaid)
                .chain(TIERS)
                .map(|pay| tier(pay, card.current))
                .collect(),
        }
    }

    /// Where the buttons of a row are: right-aligned, the back arrow alone on the left.
    fn over_rects(&self, buttons: &[Button]) -> Vec<Rect> {
        // Beside the remembered multiplier and its arrow the padding shrinks, or four buttons do not fit.
        let pad = if buttons.iter().any(|b| b.style == Style::Arrow) {
            8.0
        } else {
            12.0
        };
        let sizes: Vec<(f32, f32)> = buttons
            .iter()
            .map(|b| match b.style {
                Style::Plain | Style::Solid => (self.measure.width(&b.label, Font::Ui, 13.0, 600) + pad * 2.0, 4.0),
                Style::Arrow => (20.0, 1.0),
                Style::Tier(_) => (self.measure.width(&b.label, Font::Ui, 12.5, 600) + 12.0, 3.0),
                Style::Back => (28.0, 0.0),
            })
            .collect();
        let mut x = CARD.right() - 11.0;
        let mut rects = vec![Rect::new(CARD.x + 8.0, CARD.y + 12.0, 28.0, 28.0); buttons.len()];
        for (i, (width, gap)) in sizes.iter().enumerate().rev() {
            if buttons[i].style == Style::Back {
                continue;
            }
            x -= width;
            rects[i].x = x;
            rects[i].w = *width;
            x -= gap;
        }
        rects
    }

    /// For hit testing: the buttons of a card at rest.
    pub(super) fn over_buttons(&self, mono: f64) -> Vec<(Id, Rect, bool)> {
        match &self.over.card {
            Some(card)
                if mono - card.since >= IN && card.swapped.is_none_or(|(at, _)| mono - at >= SWAP.0 + SWAP.1) =>
            {
                self.over_rects(&self.over_row(card, card.row))
                    .into_iter()
                    .enumerate()
                    .map(|(i, rect)| (Id::OverButton(i as u8), rect, true))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn over_press(&mut self, id: Id, now: Now) {
        let i = match id {
            Id::OverButton(i) => usize::from(i),
            // The chip: its card, or away with the one that is there. The missed days go first.
            _ => {
                if self.over.card.is_some() {
                    self.over_dismiss(now.mono);
                } else if !self.ask_room() {
                    self.over_open(Topic::Actions, now.mono);
                }
                return;
            }
        };
        let Some(card) = &self.over.card else { return };
        let row = card.row;
        let Some(act) = self.over_row(card, row).get(i).map(|button| button.act) else {
            return;
        };
        let at = whole_second(now.wall);
        let before_end = self.open_since_before_end();
        let (settings, holidays) = (&mut self.settings, &self.holidays);
        let changed = match act {
            Act::Open(to) => {
                if let Some(card) = &mut self.over.card {
                    (card.swapped, card.row) = (Some((now.mono, row)), to);
                }
                self.over.live = true;
                return;
            }
            Act::Off => salary::answer_still_working(settings, holidays, None, at, before_end),
            Act::Pay(pay) if row == Row::Change => salary::change_pay(settings, holidays, pay, at),
            Act::Pay(pay) => {
                let changed = salary::answer_still_working(settings, holidays, Some(pay), at, before_end);
                // A rest day became a working day: its end of work asks again (R20).
                if changed && settings.overtime.is_none() {
                    self.over.asked = false;
                }
                changed
            }
            Act::Rest => salary::rest_today(settings, holidays, at),
            Act::Leave => salary::off_now(settings, holidays, at),
            Act::Undo => salary::undo_last(settings, holidays, at),
            Act::MakeUp(works) => salary::answer_make_up(settings, holidays, works, at),
        };
        self.over_dismiss(now.mono);
        if changed {
            self.save();
        }
        self.recompute(at, now);
        self.advance(now);
    }

    /// Lock and sleep end a running overtime segment, and so does the exit (R16). Back from the first
    /// two, the question comes again (R9d).
    pub(super) fn over_system(&mut self, event: super::SystemEvent, now: Now) {
        use super::SystemEvent::{Exit, Locked, Resume, Suspend, Unlocked};
        match event {
            Locked | Suspend | Exit => {
                let at = whole_second(now.wall);
                if salary::stop_overtime(&mut self.settings, &self.holidays, at) {
                    self.over.stopped = event != Exit;
                    self.over_hidden();
                    self.save();
                    self.recompute(at, now);
                }
            }
            Unlocked | Resume => {
                if std::mem::take(&mut self.over.stopped) {
                    (self.over.unlocked, self.over.check) = (true, true);
                }
            }
        }
    }

    /// One button at rest, into `list`.
    fn over_button(&self, list: &mut List, id: Id, button: &Button, rect: Rect, joined: bool, lit: bool) {
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let solid = if lit { Color::hex(0x173A26, 1.0) } else { GREEN };
        let label = |list: &mut List, size: f32, weight: u16, color: Color| {
            list.text(
                id,
                &button.label,
                (cx, rect.y),
                Align::Center,
                (size, weight, rect.h),
                color,
            );
        };
        let icon = |list: &mut List, icon: Icon, size: f32, color: Color| {
            list.push(
                id,
                Kind::Icon {
                    icon,
                    rect: Rect::new(cx - size / 2.0, cy - size / 2.0, size, size),
                    color,
                    rotation: 0.0,
                },
            );
        };
        let hover = Color::rgba(0, 0, 0, if lit { 0.06 } else { 0.0 });
        match button.style {
            Style::Plain => {
                list.fill(id, rect, 8.0, hover);
                label(list, 13.0, 400, SOFT);
            }
            Style::Solid => {
                list.fill(id, rect, 8.0, solid);
                // Square towards the arrow block that follows.
                if joined {
                    list.fill(id, Rect::new(rect.right() - 8.0, rect.y, 8.0, rect.h), 0.0, solid);
                }
                label(list, 13.0, 600, WHITE);
            }
            Style::Arrow => {
                list.fill(id, rect, 8.0, solid);
                list.fill(id, Rect::new(rect.x, rect.y, 8.0, rect.h), 0.0, solid);
                icon(list, Icon::Down, 11.0, WHITE);
            }
            Style::Tier(true) => {
                list.fill(id, rect, 7.0, solid);
                label(list, 12.5, 600, WHITE);
            }
            Style::Tier(false) => {
                list.fill(id, rect, 7.0, Color::rgba(0, 0, 0, if lit { 0.09 } else { 0.045 }));
                label(list, 12.5, 400, SOFT);
            }
            Style::Back => {
                list.fill(id, rect, 8.0, hover);
                icon(list, Icon::Back, 14.0, SOFT);
            }
        }
    }

    /// One row at rest, as its parts in order: the lead (main row only), then each button.
    fn over_parts(&self, card: &Card, row: Row, now: Now) -> Vec<List> {
        let mut parts = Vec::new();
        if row == Row::Main {
            let mut part = List(Vec::new());
            let (weight, color) = if card.topic == Topic::Actions {
                (400, MUTED)
            } else {
                (600, INK)
            };
            part.text(
                Id::Over,
                &card.lead,
                (CARD.x + 14.0, CARD.y),
                Align::Left,
                (13.0, weight, CARD.h),
                color,
            );
            parts.push(part);
        }
        let buttons = self.over_row(card, row);
        let over = |r: Rect| self.hover.is_some_and(|(x, y)| r.contains(x, y + self.height(now)));
        for (i, (button, rect)) in buttons.iter().zip(self.over_rects(&buttons)).enumerate() {
            let mut part = List(Vec::new());
            let joined = buttons.get(i + 1).is_some_and(|next| next.style == Style::Arrow);
            self.over_button(&mut part, Id::OverButton(i as u8), button, rect, joined, over(rect));
            parts.push(part);
        }
        parts
    }

    pub(super) fn over(&self, list: &mut List, now: Now) {
        // (scale, how far below its place, opacity), about the point the card grows from.
        let (card, (scale, down, alpha)) = match (&self.over.left, &self.over.card) {
            (Some((at, card)), _) => {
                let e = run("power2.in", now.mono - at, OUT);
                (card, (mix(1.0, 0.9, e), 6.0 * e, 1.0 - e))
            }
            (None, Some(card)) if now.mono >= card.since => {
                let e = run("back.out(1.7)", now.mono - card.since, IN);
                (card, (mix(0.7, 1.0, e), 12.0 * (1.0 - e), e.min(1.0)))
            }
            _ => return,
        };
        let mut all = List(Vec::new());
        // The same soft shadow, plate and border as the question about missed days.
        for (grow, shade) in [(5.0, 0.025), (3.0, 0.035), (1.5, 0.05)] {
            all.fill(
                Id::Over,
                Rect::new(
                    CARD.x - grow,
                    CARD.y - grow + 3.0,
                    CARD.w + grow * 2.0,
                    CARD.h + grow * 2.0,
                ),
                RADIUS + grow,
                Color::rgba(0, 0, 0, shade),
            );
        }
        all.fill(Id::Over, CARD, RADIUS, Color::hex(0xFFFDFA, 1.0));
        all.push(
            Id::Over,
            Kind::Border {
                rect: CARD,
                radius: RADIUS,
                color: Color::rgba(0, 0, 0, 0.10),
                width: 1.0,
            },
        );
        // The row, or the one it trades places with.
        let swap = card.swapped.map(|(at, from)| (now.mono - at, from));
        let leaving = swap.filter(|&(t, _)| t < SWAP.0);
        let row = leaving.map_or(card.row, |(_, from)| from);
        // How far to the right of its place part `i` is, and how much of it shows.
        let moves = |i: usize| match (leaving, swap) {
            (Some((t, _)), _) => {
                let e = run("power2.in", t, SWAP.0);
                (-8.0 * e, 1.0 - e)
            }
            (None, Some((t, _))) => {
                let e = run("power2.out", t - SWAP.0 - SWAP.2 * i as f64, SWAP.1);
                (10.0 * (1.0 - e), e)
            }
            (None, None) => (0.0, 1.0),
        };
        for (i, part) in self.over_parts(card, row, now).into_iter().enumerate() {
            let (dx, show) = moves(i);
            for mut item in part.0 {
                nudge(&mut item.kind, (0.0, 0.0), 1.0, (dx, 0.0));
                fade(&mut item.kind, show);
                all.0.push(item);
            }
        }
        // What is left of its stay: a hairline along the bottom that runs out towards the left.
        if card.topic != Topic::Actions && card.row == Row::Main && card.swapped.is_none() {
            let running = self.over.left.is_none() && !self.over_hovered();
            let elapsed = card.elapsed + if running { (now.mono - card.clock).max(0.0) } else { 0.0 };
            let left = (1.0 - elapsed / STAY).clamp(0.0, 1.0) as f32;
            all.fill(
                Id::Over,
                Rect::new(CARD.x + 14.0, CARD.bottom() - 2.0, (CARD.w - 28.0) * left, 2.0),
                0.0,
                Color::rgba(31, 74, 49, 0.4),
            );
        }
        for mut item in all.0 {
            nudge(&mut item.kind, (CARD.x + 28.0, CARD.bottom()), scale, (0.0, down));
            fade(&mut item.kind, alpha);
            list.0.push(item);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::DARK;
    use crate::salary::{Date, DateTime, DayChangeKind, Holidays, Overtime, Pay, Settings, hm};
    use crate::scene::{Font, HEAD, Id, Kind, PANEL_HEIGHT, TextMeasure};
    use crate::widget::{Now, Pointer, SystemEvent, Widget, WindowOp};

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    const TUESDAY: Date = Date::new(2026, 11, 10);

    /// `mono` seconds after 17:59:58 on `date`: work ends at 18:00:00, mono 2.
    fn on(date: Date, mono: f64) -> Now {
        Now {
            wall: DateTime {
                date,
                secs: 64798.0 + mono,
            },
            mono,
        }
    }
    fn at(mono: f64) -> Now {
        on(TUESDAY, mono)
    }
    /// 3600 a day over 9 hours: 400 an hour.
    fn settings() -> Settings {
        Settings {
            monthly_salary: 86400.0,
            pay_days_per_month: 24.0,
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            lunch_enabled: false,
            is_expanded: true,
            ..Settings::default()
        }
    }
    /// Ticks through every 0.1 s of `from..=to` on `date`.
    fn run(w: &mut Widget, date: Date, from: f64, to: f64) {
        let mut step = (from * 10.0).round() as i32;
        while f64::from(step) / 10.0 <= to {
            w.tick(on(date, f64::from(step) / 10.0));
            step += 1;
        }
    }
    fn click(w: &mut Widget, id: Id, now: Now) {
        let r = w.scene(now).rect(id).unwrap();
        for kind in [Pointer::Move, Pointer::Down, Pointer::Up] {
            w.pointer(kind, r.x + r.w / 2.0, r.y + r.h / 2.0, now);
        }
    }
    /// The card's texts, left to right as drawn.
    fn texts(w: &Widget, now: Now) -> Vec<String> {
        w.scene(now)
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                Kind::Text { text, .. } if matches!(i.id, Id::Over | Id::OverButton(_)) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
    fn text_of(w: &Widget, id: Id, now: Now) -> String {
        w.scene(now)
            .find(id)
            .find_map(|i| match &i.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap()
    }
    fn saved(w: &mut Widget) -> bool {
        w.take_ops().iter().any(|op| matches!(op, WindowOp::SaveSettings(_)))
    }

    #[test]
    fn the_end_of_work_asks_and_unpaid_overtime_turns_the_card_dark_until_the_lock_stops_it() {
        let mut w = Widget::new(settings(), Box::new(Half), at(0.0));
        run(&mut w, TUESDAY, 0.0, 2.0);
        // The chip bounces to 1.18 and the card grows out of it above the window.
        let resting = w.scene(at(1.9)).rect(Id::Chip).unwrap();
        assert!((w.scene(at(2.12)).rect(Id::Chip).unwrap().h - resting.h * 1.18).abs() < 1e-4);
        assert!(w.scene(at(2.1)).find(Id::Over).next().is_none());
        run(&mut w, TUESDAY, 2.1, 2.7);
        assert_eq!(texts(&w, at(2.7)), ["还在搬砖？", "下班了", "白干", "有加班费"]);
        assert!(w.take_ops().contains(&WindowOp::SetRegion(Some(PANEL_HEIGHT + HEAD))));
        assert!(w.animating(at(2.7)) && !w.ambient(at(2.7)));

        // "白干": the segment starts when work ended, since the program was open all along (R14).
        click(&mut w, Id::OverButton(1), at(2.7));
        let segment = w.settings().overtime.unwrap();
        assert_eq!((segment.start, segment.pay), (64800.0, Pay::Unpaid));
        assert!(saved(&mut w));
        assert_eq!(text_of(&w, Id::Chip, at(2.7)), "做慈善");
        // The card leaves; 1.2 s later the panel's card is dark and holds the three figures.
        run(&mut w, TUESDAY, 2.8, 5.0);
        assert!(texts(&w, at(5.0)).is_empty());
        let s = w.scene(at(5.0));
        assert!(matches!(s.find(Id::Card).next().unwrap().kind, Kind::Fill { color, .. } if color == DARK));
        let figures: Vec<_> = s
            .find(Id::Unpaid)
            .filter_map(|i| match &i.kind {
                Kind::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            [
                "今天白干",
                "0 小时 0 分",
                "捐给老板",
                "¥0.33",
                "本月白干",
                "0 小时 0 分"
            ]
        );
        assert!(s.find(Id::Percent).next().is_none() && text_of(&w, Id::Countdown, at(5.0)) == "+00:00:03");

        // The lock ends the segment a minute in and saves; back from it the question returns, with the
        // remembered answer first.
        w.system(SystemEvent::Locked, at(62.0));
        assert_eq!(w.settings().overtime, None);
        assert_eq!(w.settings().today_unpaid_secs, 60.0);
        assert!(saved(&mut w));
        w.system(SystemEvent::Unlocked, at(70.0));
        run(&mut w, TUESDAY, 70.0, 70.7);
        assert_eq!(texts(&w, at(70.7)), ["还在搬砖？", "白干", "下班了", "有加班费"]);
        // "下班了": no more questions today.
        click(&mut w, Id::OverButton(1), at(70.7));
        assert_eq!(w.settings().answered_off, Some(TUESDAY));
        run(&mut w, TUESDAY, 70.8, 75.0);
        assert!(texts(&w, at(75.0)).is_empty());
    }

    #[test]
    fn an_unanswered_question_leaves_after_twelve_seconds_the_pointer_does_not_count() {
        let mut w = Widget::new(settings(), Box::new(Half), at(0.0));
        run(&mut w, TUESDAY, 0.0, 3.0);
        // Three seconds with the pointer on the card.
        w.pointer(Pointer::Move, 180.0, -30.0, at(3.0));
        run(&mut w, TUESDAY, 3.1, 6.0);
        w.pointer(Pointer::Leave, 0.0, 0.0, at(6.0));
        // It appeared at 2.15: without the pause it would be gone at 14.15.
        run(&mut w, TUESDAY, 6.1, 16.0);
        assert!(!texts(&w, at(16.0)).is_empty());
        run(&mut w, TUESDAY, 16.1, 18.0);
        assert!(texts(&w, at(18.0)).is_empty() && !w.animating(at(18.0)));
        // Not answered means not working, and it does not ask twice.
        assert_eq!(w.settings().overtime, None);
        run(&mut w, TUESDAY, 18.1, 30.0);
        assert!(texts(&w, at(30.0)).is_empty());
    }

    #[test]
    fn the_remembered_multiplier_comes_first_and_its_arrow_opens_the_tiers() {
        let mut w = Widget::new(
            Settings {
                last_overtime_pay: Some(Pay::X1_5),
                ..settings()
            },
            Box::new(Half),
            at(0.0),
        );
        run(&mut w, TUESDAY, 0.0, 2.7);
        assert_eq!(texts(&w, at(2.7)), ["还在搬砖？", "加班费 ×1.5", "下班了", "白干"]);
        // Everything fits between the question and the card's right edge.
        let s = w.scene(at(2.7));
        assert!(s.rect(Id::OverButton(0)).unwrap().x >= 22.0 + 14.0 + 5.0 * 6.5);
        click(&mut w, Id::OverButton(1), at(2.7));
        run(&mut w, TUESDAY, 2.8, 3.4);
        assert_eq!(texts(&w, at(3.4)), ["×1", "×1.25", "×1.35", "×1.5", "×2", "×3"]);
        // With the tiers open it stays until answered.
        run(&mut w, TUESDAY, 3.5, 20.0);
        click(&mut w, Id::OverButton(5), at(20.0));
        let segment = w.settings().overtime.unwrap();
        assert_eq!((segment.start, segment.pay), (64800.0, Pay::X2));
        assert_eq!(w.settings().last_overtime_pay, Some(Pay::X2));
        run(&mut w, TUESDAY, 20.1, 21.0);
        assert_eq!(text_of(&w, Id::Chip, at(21.0)), "加班中");
        assert_eq!(text_of(&w, Id::Countdown, at(21.0)), "+00:00:19");
        // 19 s at 400 an hour, twice.
        assert_eq!(text_of(&w, Id::Percent, at(21.0)), "+¥4.22");
    }

    #[test]
    fn the_chip_offers_what_can_be_changed_today_and_the_last_step_can_be_taken_back() {
        // 15:00:00 at mono 0.
        let noon = |mono: f64| Now {
            wall: DateTime {
                date: TUESDAY,
                secs: 54000.0 + mono,
            },
            mono,
        };
        let mut w = Widget::new(settings(), Box::new(Half), noon(0.0));
        w.tick(noon(0.5));
        click(&mut w, Id::Chip, noon(1.0));
        w.tick(noon(1.5));
        assert_eq!(texts(&w, noon(1.5)), ["搬砖中", "今天休息", "提前跑路"]);
        // A press beside the card sends it away.
        w.pointer(Pointer::Down, 100.0, 300.0, noon(1.5));
        w.pointer(Pointer::Up, 100.0, 300.0, noon(1.5));
        w.tick(noon(2.0));
        assert!(texts(&w, noon(2.0)).is_empty());

        click(&mut w, Id::Chip, noon(2.0));
        w.tick(noon(2.5));
        click(&mut w, Id::OverButton(1), noon(2.5));
        let change = w.settings().day_changes[&TUESDAY];
        assert_eq!((change.kind, change.off_at), (DayChangeKind::OffNow, Some(54002)));
        assert!(saved(&mut w));
        w.tick(noon(3.0));
        click(&mut w, Id::Chip, noon(3.0));
        w.tick(noon(3.5));
        assert_eq!(texts(&w, noon(3.5)), ["已收工", "白干", "有加班费", "刚点错了"]);
        click(&mut w, Id::OverButton(2), noon(3.5));
        assert!(w.settings().day_changes.is_empty());
        assert_eq!(text_of(&w, Id::Chip, noon(3.5)), "搬砖中");
    }

    #[test]
    fn the_eve_of_a_make_up_day_is_asked_first_and_then_the_usual_question() {
        let (friday, saturday) = (Date::new(2026, 11, 13), Date::new(2026, 11, 14));
        let mut w = Widget::new(settings(), Box::new(Half), on(friday, 0.0));
        let mut holidays = Holidays::default();
        holidays.set(saturday, None);
        w.set_holidays(holidays, on(friday, 0.0));
        run(&mut w, friday, 0.0, 2.7);
        assert_eq!(texts(&w, on(friday, 2.7)), ["明天调休，得上吗", "不上", "上"]);
        click(&mut w, Id::OverButton(0), on(friday, 2.7));
        assert_eq!(w.settings().day_changes[&saturday].kind, DayChangeKind::NoMakeUp);
        run(&mut w, friday, 2.8, 4.0);
        assert_eq!(texts(&w, on(friday, 4.0))[0], "还在搬砖？");
    }

    #[test]
    fn a_segment_left_by_a_killed_program_is_dropped_at_startup() {
        let left = Settings {
            overtime: Some(Overtime {
                date: TUESDAY,
                start: 64800.0,
                pay: Pay::X2,
            }),
            ..settings()
        };
        let mut w = Widget::new(left, Box::new(Half), at(100.0));
        assert_eq!(w.settings().overtime, None);
        assert!(saved(&mut w));
    }

    #[test]
    fn an_amount_resting_just_under_a_whole_yuan_does_not_flash_the_coin_while_the_card_keeps_frames_coming() {
        // 1000 a day over 10.8 hours: the day's total computes to 999.9999999999999.
        let real = Settings {
            monthly_salary: 24000.0,
            pay_days_per_month: 24.0,
            work_start: hm(9, 30),
            work_end: hm(21, 48),
            lunch_start: hm(12, 0),
            lunch_end: hm(13, 30),
            lunch_enabled: true,
            is_expanded: true,
            ..Settings::default()
        };
        let late = |mono: f64| Now {
            wall: DateTime {
                date: TUESDAY,
                secs: 78478.0 + mono,
            },
            mono,
        };
        let mut w = Widget::new(real, Box::new(Half), late(0.0));
        let mut flashes = 0;
        for step in 0..600 {
            let t = f64::from(step) / 60.0;
            let before = w.flash;
            w.tick(late(t));
            flashes += usize::from(w.flash != before);
        }
        assert_eq!(flashes, 0);
    }
}
