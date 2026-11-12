//! The question about missed workdays (ticket 26), the prototype's `DLG.C`: a soft card that floats above
//! the window's top edge in every view while workdays wait for an answer. Its items lie above the scene
//! box (negative y); the Renderer draws them outside the window's own shape.

use super::{GREEN, INK, List, Now, WHITE, Widget, WindowOp, ease, rest, whole_second};
use crate::salary;
use crate::scene::{Align, Color, Font, HEAD, Id, Kind, MINI_HEIGHT, PANEL_HEIGHT, Rect};

/// The card, in scene coordinates: 8 above the window, centred.
const BOX: Rect = Rect::new(22.0, -88.0, 316.0, 80.0);
const RADIUS: f32 = 14.0;
/// It rises 8 DIPs and fades in over this long on power2.out; an answer sinks it 6 and fades it on power2.in.
const IN: (f64, f32) = (0.32, 8.0);
const OUT: (f64, f32) = (0.18, 6.0);
/// The row of controls: its top, and the height of the two answers.
const ROW: (f32, f32) = (BOX.y + 39.0, 28.0);
/// With a single day there is no stepper: the question and the two answers share one row, and the card
/// is only as high as that row and its padding.
const ONE: Rect = Rect::new(BOX.x, -60.0, BOX.w, 52.0);

pub(super) struct Ask {
    /// When the card started to appear; None with nothing to ask or with the window in the tray.
    since: Option<f64>,
    /// How many days wait, and how many of them the stepper says were worked.
    count: u32,
    days: u32,
    /// An answer was given: when, and the count and days the card showed. It leaves with those.
    left: Option<(f64, u32, u32)>,
    /// True from the first frame of an appearance or a leave until the tick that finds it over.
    pub live: bool,
    /// The region last asked for.
    region: Option<f32>,
}

impl Ask {
    pub fn new(region: Option<f32>) -> Ask {
        Ask {
            since: None,
            count: 0,
            days: 0,
            left: None,
            live: false,
            region,
        }
    }
}

impl Widget {
    /// Called by every tick, after the snapshot is current.
    pub(super) fn ask_tick(&mut self, now: Now) {
        let pending = self.snapshot.pending_days;
        if pending == 0 || self.eggs.hidden {
            self.ask.since = None;
        } else if self.ask.since.is_none() {
            self.ask.since = Some(now.mono);
        }
        if pending != self.ask.count {
            (self.ask.count, self.ask.days) = (pending, pending);
        }
        if self.ask.left.is_some_and(|(at, ..)| now.mono - at >= OUT.0) {
            self.ask.left = None;
        }
        self.ask.live = self.ask.left.is_some() || self.ask.since.is_some_and(|at| now.mono - at < IN.0);
        self.sync_region();
    }

    /// The card is there, arriving, resting or leaving.
    pub(super) fn ask_room(&self) -> bool {
        self.ask.since.is_some() || self.ask.left.is_some()
    }

    /// Asks the Shell for the window region the current view and the card need, when that changed.
    pub(super) fn sync_region(&mut self) {
        let room = if self.ask_room() || self.over.room() || self.guide_room() {
            HEAD
        } else {
            0.0
        };
        let region = if self.change.is_none() && rest(self.view, self.origin).frame == 0.0 {
            Some(MINI_HEIGHT + room)
        } else if room > 0.0 {
            Some(PANEL_HEIGHT + room)
        } else {
            None
        };
        if region != self.ask.region {
            self.ask.region = region;
            self.ops.push(WindowOp::SetRegion(region));
        }
    }

    /// What the card shows at `mono`: waiting days, days worked, opacity, and how far below its place it is.
    fn asking(&self, mono: f64) -> Option<(u32, u32, f32, f32)> {
        if let Some((at, count, days)) = self.ask.left {
            let e = ease("power2.in").at(((mono - at) / OUT.0).clamp(0.0, 1.0)) as f32;
            return (e < 1.0).then_some((count, days, 1.0 - e, OUT.1 * e));
        }
        let e = ease("power2.out").at(((mono - self.ask.since?) / IN.0).clamp(0.0, 1.0)) as f32;
        (self.ask.count > 0).then_some((self.ask.count, self.ask.days, e, IN.1 * (1.0 - e)))
    }

    /// The card's controls and where they are: fewer, more (only with several days), no, yes.
    fn ask_controls(&self, count: u32) -> [(Id, Rect, &'static str); 4] {
        let (no, yes) = if count > 1 {
            (
                self.settings.language.text("ask.none"),
                self.settings.language.text("ask.ok"),
            )
        } else {
            (
                self.settings.language.text("ask.no"),
                self.settings.language.text("ask.yes"),
            )
        };
        let width = |text| self.measure.width(text, Font::Ui, 13.0, 600) + 24.0;
        let top = if count > 1 { ROW.0 } else { ONE.y + 12.0 };
        let yes_rect = Rect::new(BOX.right() - 14.0 - width(yes), top, width(yes), ROW.1);
        let no_rect = Rect::new(yes_rect.x - 4.0 - width(no), top, width(no), ROW.1);
        let more = BOX.x
            + 14.0
            + 26.0
            + 2.0
            + 22.0
            + 2.0
            + self
                .measure
                .width(self.settings.language.text("ask.count_suffix"), Font::Ui, 13.0, 400)
            + 8.0;
        [
            (Id::AskLess, Rect::new(BOX.x + 14.0, ROW.0 + 1.0, 26.0, 26.0), ""),
            (Id::AskMore, Rect::new(more, ROW.0 + 1.0, 26.0, 26.0), ""),
            (Id::AskNo, no_rect, no),
            (Id::AskYes, yes_rect, yes),
        ]
    }

    /// For hit testing: the controls that take a click now. None while the card arrives or leaves.
    pub(super) fn ask_buttons(&self, mono: f64) -> Vec<(Id, Rect, bool)> {
        match self.asking(mono) {
            Some((count, _, opacity, _)) if self.ask.left.is_none() && opacity >= 1.0 => self
                .ask_controls(count)
                .into_iter()
                .filter(|(id, ..)| count > 1 || matches!(id, Id::AskNo | Id::AskYes))
                .map(|(id, rect, _)| (id, rect, true))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn ask_press(&mut self, id: Id, now: Now) {
        match id {
            Id::AskLess => self.ask.days = self.ask.days.saturating_sub(1),
            Id::AskMore => self.ask.days = (self.ask.days + 1).min(self.ask.count),
            _ => {
                let days = if id == Id::AskYes { self.ask.days } else { 0 };
                let (count, reached) = (self.ask.count, self.snapshot.goal_reached);
                let at = whole_second(now.wall);
                if salary::answer_attendance(&mut self.settings, &self.holidays, days, at).is_ok() {
                    self.ask.left = Some((now.mono, count, days));
                    self.ask.live = true;
                    self.save();
                    self.recompute(at, now);
                    self.advance(now);
                    if self.snapshot.goal_reached && !reached && !self.wish_unset() {
                        self.play(false, now.mono + OUT.0);
                    }
                }
            }
        }
    }

    pub(super) fn ask(&self, list: &mut List, now: Now) {
        let Some((count, days, opacity, down)) = self.asking(now.mono) else {
            return;
        };
        let faded = |color: Color| Color {
            a: color.a * opacity,
            ..color
        };
        let moved = |r: Rect| Rect::new(r.x, r.y + down, r.w, r.h);
        let card = moved(if count > 1 { BOX } else { ONE });
        // A soft shadow from three wider, fainter plates a little below the card. They end at the window's
        // top edge at rest: what reaches into the scene box would be drawn as part of the window.
        for (grow, alpha) in [(5.0, 0.025), (3.0, 0.035), (1.5, 0.05)] {
            list.fill(
                Id::Ask,
                Rect::new(
                    card.x - grow,
                    card.y - grow + 3.0 - down,
                    card.w + grow * 2.0,
                    card.h + grow * 2.0,
                ),
                RADIUS + grow,
                faded(Color::rgba(0, 0, 0, alpha)),
            );
        }
        list.fill(Id::Ask, card, RADIUS, faded(Color::hex(0xFFFDFA, 1.0)));
        list.push(
            Id::Ask,
            Kind::Border {
                rect: card,
                radius: RADIUS,
                color: faded(Color::rgba(0, 0, 0, 0.10)),
                width: 1.0,
            },
        );
        let question = if count > 1 {
            self.settings
                .language
                .format("ask.many", &[("count", count.to_string())])
        } else {
            self.settings.language.text("ask.one").to_string()
        };
        list.text(
            Id::Ask,
            &question,
            (card.x + 14.0, card.y + if count > 1 { 12.0 } else { 0.0 }),
            Align::Left,
            (13.0, 600, if count > 1 { 19.0 } else { ONE.h }),
            faded(INK),
        );
        let over = |r: Rect| self.hover.is_some_and(|(x, y)| r.contains(x, y + self.height(now)));
        for (id, rect, label) in self.ask_controls(count) {
            let lit = over(rect);
            let rect = moved(rect);
            let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            match id {
                Id::AskLess | Id::AskMore if count > 1 => {
                    let tint = if lit { 0.18 } else { 0.10 };
                    list.fill(id, rect, 8.0, faded(Color { a: tint, ..GREEN }));
                    list.fill(id, Rect::new(cx - 5.0, cy - 0.75, 10.0, 1.5), 0.0, faded(GREEN));
                    if id == Id::AskMore {
                        list.fill(id, Rect::new(cx - 0.75, cy - 5.0, 1.5, 10.0), 0.0, faded(GREEN));
                    }
                }
                Id::AskNo => {
                    let tint = if lit { 0.06 } else { 0.0 };
                    list.fill(id, rect, 8.0, faded(Color::rgba(0, 0, 0, tint)));
                    let ink = faded(Color::hex(0x3A3A3A, 1.0));
                    list.text(id, label, (cx, rect.y), Align::Center, (13.0, 400, rect.h), ink);
                }
                Id::AskYes => {
                    let plate = if lit { Color::hex(0x173A26, 1.0) } else { GREEN };
                    list.fill(id, rect, 8.0, faded(plate));
                    list.text(
                        id,
                        label,
                        (cx, rect.y),
                        Align::Center,
                        (13.0, 600, rect.h),
                        faded(WHITE),
                    );
                }
                _ => {}
            }
        }
        if count > 1 {
            let x = card.x + 14.0 + 26.0 + 2.0;
            let y = ROW.0 + 1.0 + down;
            list.text_as(
                Id::Ask,
                Font::Mono,
                &days.to_string(),
                (x + 11.0, y),
                Align::Center,
                (15.0, 500, 26.0),
                faded(INK),
            );
            list.text(
                Id::Ask,
                self.settings.language.text("ask.count_suffix"),
                (x + 24.0, y),
                Align::Left,
                (13.0, 400, 26.0),
                faded(INK),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::salary::{Date, DateTime, Settings, hm};
    use crate::scene::{Font, HEAD, Id, Kind, MINI_HEIGHT, PANEL_HEIGHT, TextMeasure};
    use crate::widget::{Now, Pointer, TrayCommand, Widget, WindowOp};

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    /// Monday 2026-11-16, 10:00: last open on Wednesday the 11th, so Thursday and Friday wait.
    fn at(mono: f64) -> Now {
        Now {
            wall: DateTime::new(2026, 11, 16, 10, 0, mono),
            mono,
        }
    }
    fn settings(is_expanded: bool) -> Settings {
        Settings {
            monthly_salary: 24000.0,
            pay_days_per_month: 24.0,
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            lunch_enabled: false,
            last_open_date: Some(Date::new(2026, 11, 11)),
            attendance_month: Some(Date::new(2026, 11, 1)),
            attended_days: 7,
            is_expanded,
            ..Settings::default()
        }
    }
    /// Started a second earlier, so the tick at 10:00:00 is the first one of a new second and settles.
    fn start(settings: Settings) -> Widget {
        let now = Now {
            wall: DateTime::new(2026, 11, 16, 9, 59, 59.0),
            mono: -1.0,
        };
        Widget::new(settings, Box::new(Half), now)
    }
    fn click(w: &mut Widget, id: Id, now: Now) {
        let r = w.scene(now).rect(id).unwrap();
        for kind in [Pointer::Move, Pointer::Down, Pointer::Up] {
            w.pointer(kind, r.x + r.w / 2.0, r.y + r.h / 2.0, now);
        }
    }
    fn regions(w: &mut Widget) -> Vec<Option<f32>> {
        w.take_ops()
            .into_iter()
            .filter_map(|op| match op {
                WindowOp::SetRegion(r) => Some(r),
                _ => None,
            })
            .collect()
    }
    fn texts(w: &Widget, now: Now) -> Vec<String> {
        w.scene(now)
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                Kind::Text { text, .. } if matches!(i.id, Id::Ask | Id::AskNo | Id::AskYes) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn missed_days_are_asked_above_the_window_and_the_answer_is_booked_and_saved() {
        for expanded in [false, true] {
            let mut w = start(settings(expanded));
            w.tick(at(0.0));
            // The window grows a region for the card, in the mini view on top of its own.
            let height = if expanded { PANEL_HEIGHT } else { MINI_HEIGHT };
            assert_eq!(regions(&mut w).last(), Some(&Some(height + HEAD)));
            assert!(w.animating(at(0.1)) && !w.ambient(at(0.1)));
            // Arriving: nothing takes a click yet. At rest it lies wholly above the window.
            assert!(w.scene(at(0.1)).find(Id::Ask).count() > 0);
            w.tick(at(0.5));
            let s = w.scene(at(0.5));
            assert!(s.find(Id::Ask).all(|i| match &i.kind {
                Kind::Fill { rect, .. } | Kind::Border { rect, .. } => rect.bottom() <= 0.0 && rect.y >= -HEAD - 40.0,
                _ => true,
            }));
            assert_eq!(
                texts(&w, at(0.5)),
                ["2 个工作日没开我，上了几天？", "都没上", "确定", "2", "天上了"]
            );
            // One of the two days was worked.
            let before = w.settings().attended_days;
            click(&mut w, Id::AskLess, at(0.6));
            assert!(texts(&w, at(0.6)).contains(&"1".to_string()));
            click(&mut w, Id::AskLess, at(0.6));
            click(&mut w, Id::AskLess, at(0.6));
            click(&mut w, Id::AskMore, at(0.6));
            click(&mut w, Id::AskYes, at(0.6));
            assert_eq!(w.settings().attended_days, before + 1);
            assert!(w.settings().pending_dates.is_empty());
            assert!(
                w.take_ops()
                    .iter()
                    .any(|op| matches!(op, WindowOp::SaveSettings(s) if s.pending_dates.is_empty()))
            );
            // It leaves, then the region and the frames go back.
            assert!(w.scene(at(0.7)).find(Id::Ask).count() > 0);
            w.tick(at(0.9));
            assert_eq!(w.scene(at(0.9)).find(Id::Ask).count(), 0);
            assert_eq!(
                regions(&mut w).last(),
                Some(&if expanded { None } else { Some(MINI_HEIGHT) })
            );
        }
    }

    #[test]
    fn the_wish_bar_tells_the_savings_on_hover_until_the_wish_is_reached() {
        let mut wish = settings(true);
        wish.last_open_date = Some(Date::new(2026, 11, 13)); // nothing missed
        (wish.goal_name, wish.goal_amount, wish.goal_saved) = ("轻舟".into(), 2500.0, 300.0);
        wish.goal_started_at = Some(DateTime::new(2026, 11, 12, 9, 0, 0.0));
        let mut w = start(wish);
        w.tick(at(0.0));
        let bar = w.scene(at(0.0)).rect(Id::WishTrack).unwrap();
        w.pointer(Pointer::Move, bar.x + 100.0, bar.y + 2.0, at(0.0));
        let tip = |w: &Widget| {
            w.scene(at(0.0)).find(Id::Tooltip).find_map(|i| match &i.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
        };
        // Friday's full day (1000) was booked at the settle; Monday has earned an hour of nine (111.11) by 10:00.
        assert_eq!(tip(&w).as_deref(), Some("已攒 ¥1411.11"));
    }

    #[test]
    fn one_missed_day_has_two_plain_answers_and_the_tray_holds_the_question_back() {
        let mut one = settings(true);
        one.last_open_date = Some(Date::new(2026, 11, 12)); // only Friday the 13th is missing
        let mut w = start(one);
        w.tick(at(0.0));
        w.tick(at(0.5));
        assert_eq!(texts(&w, at(0.5)), ["上个工作日没开我，上班了吗？", "没上", "上了"]);
        assert!(w.scene(at(0.5)).rect(Id::AskLess).is_none());
        // Hidden: gone. Shown again: it arrives anew, still unanswered.
        w.hide();
        w.tick(at(0.6));
        assert_eq!(w.scene(at(0.6)).find(Id::Ask).count(), 0);
        w.tray(TrayCommand::Show, at(5.0));
        w.tick(at(5.0));
        w.tick(at(5.5));
        let month = w.settings().attended_days;
        click(&mut w, Id::AskNo, at(5.5));
        assert_eq!(w.settings().attended_days, month);
        assert!(w.settings().pending_dates.is_empty());
    }
}
