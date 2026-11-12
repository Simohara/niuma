//! Panel-only content: the prototype's `#gTop` (date, clock, timeline), the texts inside the card, and
//! `#gBot` (wish, month total, footer). Also the hover tooltips (`[data-tip]`, `#tip`).

use super::{
    BASELINE, Blend, GREEN, INK, List, MINI, MUTED, PANEL, Pose, RIGHT, TITLE_HEIGHT, View, WHITE, Widget, rest,
};
use crate::salary::WorkState;
use crate::scene::{Align, AppLook, Color, Font, Icon, Id, Kind, Rect};

const DARK: Color = Color::hex(0x3A3A3A, 1.0);
const BROWN: Color = Color::hex(0x8A5A2B, 1.0);
/// Where `#gBot` hangs at rest, the panel card's bottom edge: the tooltips only exist at rest.
const BOTTOM: f32 = PANEL.card.y + PANEL.card.h;

/// A holiday name as shown, and its font. The name comes from a data file: one made of other characters
/// is set like text the user typed, and a long one is cut.
fn holiday_name(name: &str) -> (String, Font) {
    let name = name.rsplit_once(' ').map_or(name, |(_, suffix)| suffix);
    let name: String = name.chars().take(8).collect();
    let font = if name.chars().all(AppLook::has_interface_character) {
        Font::Ui
    } else {
        Font::Typed
    };
    (name, font)
}

/// `HH:MM` of seconds since midnight.
pub(super) fn clock_text(secs: i32) -> String {
    format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

impl List {
    /// A `.abs` span: `top` is the top of its 1.3em line box.
    #[allow(clippy::too_many_arguments)] // the fields of one `Kind::Text`
    fn abs(&mut self, id: Id, font: Font, text: &str, (x, top): (f32, f32), align: Align, size: f32, color: Color) {
        self.text_as(id, font, text, (x, top), align, (size, 400, size * 1.3), color);
    }
    fn icon(&mut self, id: Id, icon: Icon, rect: Rect, color: Color) {
        self.push(
            id,
            Kind::Icon {
                icon,
                rect,
                color,
                rotation: 0.0,
            },
        );
    }
}

impl Widget {
    /// `#gTop` and `#gBot`, drawn under the card. `bottom` is the card's bottom edge, where `#gBot` hangs.
    pub(super) fn panel_groups(&self, list: &mut List, bottom: f32, mono: f64) {
        let s = &self.snapshot;
        let now = s.now;

        // Date and clock.
        let date = self.settings.language.date(now.date);
        // Set in the interface font: the weekday is text, and the digits come out in JetBrains Mono anyway.
        list.abs(
            Id::Date,
            Font::Ui,
            &date,
            (20.0, TITLE_HEIGHT + 12.0),
            Align::Left,
            12.5,
            DARK,
        );
        if let Some((rect, text, font, _)) = self.holiday_line(mono) {
            list.abs(Id::HolidayLine, font, &text, (rect.x, rect.y), Align::Left, 12.5, MUTED);
        }
        let secs = now.secs as i32;
        let clock = format!("{}:{:02}", clock_text(secs), secs % 60);
        list.abs(
            Id::Clock,
            Font::Mono,
            &clock,
            (RIGHT, TITLE_HEIGHT + 12.0),
            Align::Right,
            12.5,
            DARK,
        );

        // Timeline, or one line on a day off. `compute` only leaves `DayOff` on a workday when the schedule
        // is invalid, so outside it `work_end > work_start` and the scale below is finite.
        if s.state == WorkState::DayOff {
            let (name, rest_font) = self.holidays.holiday(now.date).map_or(
                (self.settings.language.text("rest.dayoff").to_string(), Font::Ui),
                holiday_name,
            );
            let rest_text = format!(
                "{name} {} {}",
                self.settings.language.text("punct.dot"),
                self.settings.language.text("rest.tail")
            );
            list.abs(
                Id::RestText,
                rest_font,
                &rest_text,
                (20.0, TITLE_HEIGHT + 68.0),
                Align::Left,
                12.0,
                MUTED,
            );
        } else {
            let y = TITLE_HEIGHT + 76.0;
            list.fill(
                Id::TimelineTrack,
                Rect::new(20.0, y, 320.0, 4.0),
                2.0,
                Color::rgba(0, 0, 0, 0.14),
            );
            let x = self.timeline_x(now.secs);
            let done = x - 20.0;
            list.fill(
                Id::TimelineDone,
                Rect::new(20.0, y, done, 4.0),
                done.min(4.0) / 2.0,
                GREEN,
            );
            if let Some((start, end)) = self.lunch() {
                let (a, b) = (self.timeline_x(f64::from(start)), self.timeline_x(f64::from(end)));
                list.fill(
                    Id::TimelineLunch,
                    Rect::new(a, y, b - a, 4.0),
                    2.0,
                    Color::rgba(247, 246, 243, 0.7),
                );
            }
            for x in [20.0, 338.5] {
                list.fill(Id::TimelineTicks, Rect::new(x, y - 4.0, 1.5, 12.0), 0.0, MUTED);
            }
            // A 10-wide dot with a 2-wide border in the background colour.
            list.fill(Id::TimelineNow, Rect::new(x - 5.0, y - 3.0, 10.0, 10.0), 5.0, PANEL.bg);
            list.fill(Id::TimelineNow, Rect::new(x - 3.0, y - 1.0, 6.0, 6.0), 3.0, GREEN);
            let labels = y + 9.0;
            let schedule = (self.settings.work_start, self.settings.work_end);
            list.abs(
                Id::TimelineStart,
                Font::Mono,
                &clock_text(schedule.0),
                (20.0, labels),
                Align::Left,
                11.0,
                MUTED,
            );
            if let Some(rect) = self.lunch_icon() {
                list.icon(Id::TimelineLunchIcon, Icon::Lunch, rect, Color::hex(0x8E8E8E, 1.0));
            }
            list.abs(
                Id::TimelineEnd,
                Font::Mono,
                &clock_text(schedule.1),
                (RIGHT, labels),
                Align::Right,
                11.0,
                MUTED,
            );
        }

        // Wish: name, target at the flag, a bar walking to the flag, remaining working time.
        let y = bottom;
        if self.wish_unset() {
            // A button in the style of the view toggle, centred in the wish block: it opens the settings page.
            let rect = self.wish_prompt();
            let rect = Rect::new(rect.x, rect.y - BOTTOM + y, rect.w, rect.h);
            list.fill(Id::WishName, rect, 8.0, Color::rgba(255, 255, 255, 0.55));
            list.push(
                Id::WishName,
                Kind::Border {
                    rect,
                    radius: 8.0,
                    color: Color::rgba(0, 0, 0, 0.15),
                    width: 1.0,
                },
            );
            list.abs(
                Id::WishName,
                Font::Ui,
                self.settings.language.text("wish.empty"),
                (rect.x + rect.w / 2.0, rect.y + (rect.h - 13.0 * 1.3) / 2.0),
                Align::Center,
                13.0,
                INK,
            );
        } else {
            let target = format!("¥{:.2}", s.goal_amount);
            let name_width = (RIGHT - self.measure.width(&target, Font::Mono, 12.5, 400) - 8.0 - 42.0).max(0.0);
            let mut name = self.settings.goal_name.clone();
            // The name is the user's own text.
            if self.measure.width(&name, Font::Typed, 13.5, 400) > name_width {
                name.clear();
                if self.measure.width("…", Font::Typed, 13.5, 400) <= name_width {
                    for ch in self.settings.goal_name.chars() {
                        if self.measure.width(&format!("{name}{ch}…"), Font::Typed, 13.5, 400) > name_width {
                            break;
                        }
                        name.push(ch);
                    }
                    name.push('…');
                }
            }
            list.icon(Id::WishIcon, Icon::Gift, Rect::new(20.0, y + 12.0, 16.0, 16.0), INK);
            list.abs(
                Id::WishName,
                Font::Typed,
                &name,
                (42.0, y + 11.0),
                Align::Left,
                13.5,
                INK,
            );
            list.abs(
                Id::WishTarget,
                Font::Mono,
                &target,
                (RIGHT, y + 11.5),
                Align::Right,
                12.5,
                BROWN,
            );
            let track = Rect::new(20.0, y + 41.0, 302.0, 4.0);
            let progress = if s.goal_reached {
                1.0
            } else {
                (s.goal_saved / s.goal_amount).clamp(0.0, 1.0) as f32
            };
            // The guide runs the bar ahead to full and back.
            let ahead = self.guide_wish(progress, mono);
            let progress = ahead.as_ref().map_or(progress, |show| show.fill);
            list.fill(Id::WishTrack, track, 2.0, Color::rgba(0, 0, 0, 0.12));
            let fill = track.w * progress;
            list.fill(
                Id::WishFill,
                Rect::new(track.x, track.y, fill, track.h),
                fill.min(4.0) / 2.0,
                BROWN,
            );
            self.flag(list, Rect::new(326.0, y + 31.0, 14.0, 15.0), BROWN, mono);
            if let Some(show) = &ahead {
                // What is left shrinks with the bar, then the completion line takes over.
                let t = (s.goal_amount * f64::from(1.0 - show.fill) / s.hourly_rate * 3600.0).floor() as u64;
                let left = self.settings.language.remaining(t);
                for (text, (alpha, shift), color) in [
                    (left.as_str(), show.old, MUTED),
                    (self.settings.language.text("wish.done"), show.new, BROWN),
                ] {
                    if alpha > 0.0 {
                        list.abs(
                            Id::WishRemaining,
                            Font::Ui,
                            text,
                            (20.0, y + 53.0 + shift),
                            Align::Left,
                            11.5,
                            Color { a: alpha, ..color },
                        );
                    }
                }
            } else if s.hourly_rate > 0.0 || s.goal_reached {
                let (remaining, color) = if s.goal_reached {
                    (self.settings.language.text("wish.done").to_string(), BROWN)
                } else {
                    let t = s.goal_remaining_secs.floor() as u64;
                    (self.settings.language.remaining(t), MUTED)
                };
                let (left, arrived, shift) = self.wish_roll(mono).unwrap_or((1.0, 1.0, 0.0));
                if left < 1.0 {
                    list.abs(
                        Id::WishRemaining,
                        Font::Ui,
                        &self.settings.language.remaining(0),
                        (20.0, y + 53.0 - shift * left),
                        Align::Left,
                        11.5,
                        Color { a: 1.0 - left, ..MUTED },
                    );
                }
                list.abs(
                    Id::WishRemaining,
                    Font::Ui,
                    &remaining,
                    (20.0, y + 53.0 + shift * (1.0 - arrived)),
                    Align::Left,
                    11.5,
                    Color {
                        a: color.a * arrived,
                        ..color
                    },
                );
            }
        }
        list.fill(
            Id::Divider,
            Rect::new(20.0, y + 80.0, 320.0, 1.0),
            0.0,
            Color::rgba(0, 0, 0, 0.08),
        );

        // Month total, right-aligned, digits in cells like the amount.
        list.text_as(
            Id::MonthLabel,
            Font::Ui,
            self.settings.language.text("month.label"),
            (20.0, y + 94.0),
            Align::Left,
            // Lighter than its number (JetBrains Mono Medium), which leads the row.
            (14.0, 500, 14.0 * 1.3),
            INK,
        );
        list.icon(Id::MonthInfo, Icon::Info, self.month_info(y), Color::hex(0x9A9A9A, 1.0));
        let (int, dec) = self.month.positions(mono);
        let size = 23.0;
        let width = |text: &str| self.measure.width(text, Font::Mono, size, 700);
        let digit = width("0");
        let total = width("¥") + width(".") + digit * (int.len() + dec.len()) as f32;
        // The 1.3em line box at `top` puts the baseline 0.15em lower than a 1em box would.
        let baseline = y + 89.0 + size * (BASELINE + 0.15);
        let mut x = RIGHT - total;
        list.text_as(
            Id::MonthTotal,
            Font::Mono,
            "¥",
            (x, baseline - size * BASELINE),
            Align::Left,
            (size, 700, size),
            INK,
        );
        x = self.cells(list, Id::MonthTotal, &int, x + width("¥"), baseline, size, INK);
        list.text_as(
            Id::MonthTotal,
            Font::Mono,
            ".",
            (x, baseline - size * BASELINE),
            Align::Left,
            (size, 700, size),
            INK,
        );
        self.cells(list, Id::MonthTotal, &dec, x + width("."), baseline, size, INK);

        // Footer: icons instead of labels.
        let [hourly, daily] = self.footer_icons(y);
        list.icon(Id::HourlyIcon, Icon::Hourly, hourly, MUTED);
        let value = format!("¥{:.2}", s.hourly_rate);
        list.abs(
            Id::HourlyValue,
            Font::Mono,
            &value,
            (39.0, y + 136.5),
            Align::Left,
            14.0,
            INK,
        );
        list.fill(
            Id::FooterSeparator,
            Rect::new(106.0, y + 136.0, 1.0, 20.0),
            0.0,
            Color::rgba(0, 0, 0, 0.12),
        );
        list.icon(Id::DailyIcon, Icon::DailyFull, daily, MUTED);
        let value = format!("¥{:.2}", s.daily_full);
        list.abs(
            Id::DailyValue,
            Font::Mono,
            &value,
            (141.0, y + 136.5),
            Align::Left,
            14.0,
            INK,
        );
    }

    /// The texts inside the card, placed from its corners and wiped to the left `reveal` of each.
    /// The card's own `overflow: hidden` never reaches them while any of them shows, so it is not drawn.
    pub(super) fn card_texts(&self, list: &mut List, card: Rect, reveal: f32) {
        let s = &self.snapshot;
        let mut text = |id, text: String, right: bool, top: f32, size: f32, alpha: f32| {
            let w = self.measure.width(&text, Font::Mono, size, 400);
            let (x, align) = if right {
                (card.right() - 16.0, Align::Right)
            } else {
                (card.x + 16.0, Align::Left)
            };
            let rect = Rect::new(if right { x - w } else { x }, card.y + top, w, size * 1.3);
            list.wipe(id, rect, reveal, |list| {
                list.abs(
                    id,
                    Font::Mono,
                    &text,
                    (x, rect.y),
                    align,
                    size,
                    Color { a: alpha, ..WHITE },
                );
            });
        };
        let extra = self.segment().map(|(secs, _)| secs / 3600.0);
        let hours = |hours: f64| {
            self.settings
                .language
                .format("card.hours", &[("hours", format!("{hours:.2}"))])
        };
        if s.state == WorkState::Working || extra.is_some() {
            let mut speed = self
                .settings
                .language
                .format("card.speed", &[("rate", format!("{:.4}", s.rate_per_second))]);
            // shortcut: the multiplier rides in the line's own colour; the prototype sets it bold and gold.
            if s.multiplier != 1.0 {
                speed += &format!(" ×{}", s.multiplier);
            }
            text(Id::Speed, speed, false, 74.5, 11.5, 0.85);
        }
        text(
            Id::HoursDone,
            match extra {
                Some(extra) => format!("{} +{}", hours(s.worked_hours), hours(extra)),
                None => hours(s.worked_hours),
            },
            false,
            110.0,
            11.0,
            0.7,
        );
        text(
            Id::HoursTotal,
            self.settings
                .language
                .format("card.hours", &[("hours", format!("{:.2}", s.total_hours))]),
            true,
            110.0,
            11.0,
            0.7,
        );
    }

    /// What can show a tooltip in `pose`, and its text. Only at rest: the morph moves everything.
    pub(super) fn tips(&self, pose: Pose) -> Vec<(Rect, String)> {
        let mut tips = Vec::new();
        let panel = pose == rest(View::Panel, View::Panel);
        if (panel || pose == rest(View::Mini, View::Mini))
            && let Some(countdown) = self.countdown(pose, self.snapshot.countdown_secs)
        {
            let spec = if panel { &PANEL } else { &MINI };
            let time = self
                .measure
                .width(&countdown.time, Font::Mono, countdown.size, spec.countdown.2);
            let rect = Rect::new(
                countdown.left,
                countdown.top,
                countdown.size * 1.35 + time,
                countdown.size * 1.3,
            );
            // Overtime counting up needs no explaining.
            match countdown.icon {
                Some(Icon::ClockIn) => tips.push((rect, self.settings.language.text("tip.to_work").to_string())),
                Some(_) => tips.push((rect, self.settings.language.text("tip.to_off").to_string())),
                None => {}
            }
        }
        if panel {
            if self.snapshot.state != WorkState::DayOff
                && let (Some(rect), Some((start, end))) = (self.lunch_icon(), self.lunch())
            {
                tips.push((
                    rect,
                    self.settings
                        .language
                        .format("tip.lunch", &[("start", clock_text(start)), ("end", clock_text(end))]),
                ));
            }
            if !self.wish_unset() && !self.snapshot.goal_reached {
                // The band around the wish's bar.
                tips.push((
                    Rect::new(20.0, BOTTOM + 33.0, 320.0, 20.0),
                    self.settings
                        .language
                        .format("tip.saved", &[("amount", format!("{:.2}", self.snapshot.goal_saved))]),
                ));
            }
            // With unpaid time this month, a second line says how much (R30).
            let mut month = self.settings.language.text("tip.month").to_string();
            let unpaid = (self.snapshot.month_unpaid_secs / 60.0).floor() as u64;
            if unpaid > 0 {
                month.push('\n');
                month += &self.settings.language.format(
                    "tip.month_unpaid",
                    &[("h", (unpaid / 60).to_string()), ("m", (unpaid % 60).to_string())],
                );
            }
            tips.push((self.month_info(BOTTOM), month));
            let [hourly, daily] = self.footer_icons(BOTTOM);
            tips.push((hourly, self.settings.language.text("tip.hourly").to_string()));
            tips.push((daily, self.settings.language.text("tip.daily").to_string()));
        }
        tips
    }

    /// `#tip`: 32 above the hovered element, centred on it, kept 8 inside the window's sides.
    pub(super) fn tooltip(&self, list: &mut List, pose: Pose) {
        let Some((x, y)) = self.hover else { return };
        let y = y + Blend(pose.frame).num(|s| s.height);
        let Some((target, text)) = self.tips(pose).into_iter().find(|(rect, _)| rect.contains(x, y)) else {
            return;
        };
        // 5 + 9 of padding around a 15 high line; each further line adds 16.
        let lines: Vec<&str> = text.split('\n').collect();
        let w = lines
            .iter()
            .map(|line| self.measure.width(line, Font::Ui, 12.0, 400))
            .fold(0.0, f32::max)
            + 18.0;
        let more = 16.0 * (lines.len() - 1) as f32;
        let left = (target.x + target.w / 2.0 - w / 2.0).max(8.0).min(352.0 - w);
        let rect = Rect::new(left, target.y - 32.0 - more, w, 25.0 + more);
        list.fill(Id::Tooltip, rect, 6.0, INK);
        for (i, line) in lines.into_iter().enumerate() {
            list.text(
                Id::Tooltip,
                line,
                (rect.x + rect.w / 2.0, rect.y + 16.0 * i as f32),
                Align::Center,
                (12.0, 400, 25.0),
                WHITE,
            );
        }
    }

    /// The line after the date, in order of urgency: the running update, how the last one ended, the
    /// reminder before a holiday, stale data. Its box, text and font, and whether a click starts an update.
    pub(super) fn holiday_line(&self, mono: f64) -> Option<(Rect, String, Font, bool)> {
        let today = self.snapshot.now.date;
        let (text, font, click) = if self.updating {
            (self.settings.language.text("hol.updating").to_string(), Font::Ui, false)
        } else if let Some((ok, _)) = self.updated.filter(|&(_, until)| mono < until) {
            let text = if ok {
                self.settings.language.text("hol.updated")
            } else {
                self.settings.language.text("hol.failed")
            };
            (text.to_string(), Font::Ui, false)
        } else if let Some((days, name)) = self.holidays.upcoming(today) {
            let (name, font) = holiday_name(name);
            (
                self.settings
                    .language
                    .format("hol.soon", &[("days", days.to_string()), ("name", name)]),
                font,
                false,
            )
        } else if self.holidays_stale() {
            (self.settings.language.text("hol.stale").to_string(), Font::Ui, true)
        } else {
            return None;
        };
        let text = format!("{} {text}", self.settings.language.text("punct.dot"));
        // The date is 14 characters whatever the day.
        let x =
            20.0 + self.measure.width(
                &self.settings.language.date(crate::salary::Date::new(2026, 1, 1)),
                Font::Ui,
                12.5,
                400,
            ) + 6.0;
        let rect = Rect::new(
            x,
            TITLE_HEIGHT + 12.0,
            self.measure.width(&text, font, 12.5, 400),
            12.5 * 1.3,
        );
        Some((rect, text, font, click))
    }

    /// The timeline's x for a time of day, clamped to the working day (`at()` in the prototype).
    pub(super) fn timeline_x(&self, secs: f64) -> f32 {
        let (start, end) = (f64::from(self.settings.work_start), f64::from(self.settings.work_end));
        (20.0 + 320.0 * (secs.clamp(start, end) - start) / (end - start)) as f32
    }

    /// A non-zero unpaid interval in the validated snapshot means Core accepted this lunch.
    fn lunch(&self) -> Option<(i32, i32)> {
        let paid = (self.snapshot.total_hours * 3600.0).round();
        let span = f64::from(self.settings.work_end) - f64::from(self.settings.work_start);
        (paid > 0.0 && paid < span).then_some((self.settings.lunch_start, self.settings.lunch_end))
    }

    /// The bowl under the middle of the lunch segment.
    fn lunch_icon(&self) -> Option<Rect> {
        let (start, end) = self.lunch()?;
        let middle = (self.timeline_x(f64::from(start)) + self.timeline_x(f64::from(end))) / 2.0;
        Some(Rect::new(middle - 7.0, TITLE_HEIGHT + 86.0, 14.0, 14.0))
    }

    /// No wish to show: the name or the amount is missing.
    pub(super) fn wish_unset(&self) -> bool {
        self.settings.goal_name.trim().is_empty() || self.snapshot.goal_amount <= 0.0
    }

    /// The self.settings.language.text("wish.empty") button of the panel at rest, centred in the 80 DIPs between the card and the hairline.
    pub(super) fn wish_prompt(&self) -> Rect {
        let width = self
            .measure
            .width(self.settings.language.text("wish.empty"), Font::Ui, 13.0, 400)
            + 32.0;
        Rect::new(180.0 - width / 2.0, BOTTOM + 26.0, width, 28.0)
    }

    fn month_info(&self, bottom: f32) -> Rect {
        // Follows the label, whose width differs by language (8 after it, as beside the old 本月累计).
        let label = self.settings.language.text("month.label");
        let x = 20.0 + self.measure.width(label, Font::Ui, 14.0, 500) + 8.0;
        Rect::new(x, bottom + 96.5, 14.0, 14.0)
    }

    /// 时薪 and 今日满勤.
    fn footer_icons(&self, bottom: f32) -> [Rect; 2] {
        [20.0, 122.0].map(|x| Rect::new(x, bottom + 139.0, 14.0, 14.0))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::salary::{Date, DateTime, Settings, hm};
    use crate::scene::{Font, Id, Kind, Rect, Scene, TextMeasure};
    use crate::widget::{Now, Pointer, Widget};

    #[test]
    fn holiday_font_uses_the_subset_including_japanese_and_other_interface_glyphs() {
        for calendar in [crate::salary::Calendar::CN, crate::salary::Calendar::JP] {
            let holidays = crate::platform::builtin_holidays(calendar);
            for (_, name) in holidays.days() {
                if let Some(name) = name {
                    assert_eq!(super::holiday_name(name).1, Font::Ui, "{name}");
                }
            }
        }
        // This glyph comes from translated interface text, not the built-in holiday names.
        assert_eq!(super::holiday_name("稼9"), ("稼9".to_string(), Font::Ui));
        assert_eq!(super::holiday_name("元旦🙂"), ("元旦🙂".to_string(), Font::Typed));
    }

    #[test]
    fn holiday_names_keep_the_last_suffix_and_eight_visible_characters() {
        assert_eq!(super::holiday_name("🙂 元旦"), ("元旦".to_string(), Font::Ui));
        assert_eq!(
            super::holiday_name("prefix 元旦🙂"),
            ("元旦🙂".to_string(), Font::Typed)
        );
        assert_eq!(
            super::holiday_name("元旦元旦元旦元旦🙂"),
            ("元旦元旦元旦元旦".to_string(), Font::Ui)
        );
    }

    #[test]
    fn unknown_holiday_glyph_falls_back_for_the_whole_reminder_and_rest_line() {
        let date = Date::new(2027, 1, 1);
        let at = |date| Now {
            wall: DateTime { date, secs: 36000.0 },
            mono: 0.0,
        };
        let mut widget = Widget::new(
            Settings {
                is_expanded: true,
                ..Settings::default()
            },
            Box::new(Half),
            at(Date::new(2026, 12, 31)),
        );
        let mut holidays = crate::salary::Holidays::default();
        holidays.set(date, Some("元旦🙂".into()));
        widget.set_holidays(holidays, at(Date::new(2026, 12, 31)));
        let (_, text, font, _) = widget.holiday_line(0.0).unwrap();
        assert_eq!((text.as_str(), font), ("· 再熬 1 天放元旦🙂", Font::Typed));
        widget.tick(at(date));
        let scene = widget.scene(at(date));
        assert!(scene.find(Id::RestText).any(|item| matches!(
            &item.kind,
            Kind::Text { text, font: Font::Typed, .. } if text == "元旦🙂 · 别回消息"
        )));
    }

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    fn tip(w: &Widget, now: Now) -> Option<(Rect, String)> {
        let s = w.scene(now);
        let text = s.find(Id::Tooltip).find_map(|i| match &i.kind {
            Kind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })?;
        Some((s.rect(Id::Tooltip)?, text))
    }

    #[test]
    fn tooltips_sit_above_their_target_inside_the_window() {
        // Tuesday 10:00, 09:00–18:00, lunch 12:00–13:00.
        let now = Now {
            wall: DateTime {
                date: Date::new(2026, 11, 10),
                secs: 36000.0,
            },
            mono: 0.0,
        };
        let settings = Settings {
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            lunch_end: hm(13, 0),
            is_expanded: true,
            ..Settings::default()
        };
        let mut w = Widget::new(settings.clone(), Box::new(Half), now);
        w.pointer(Pointer::Move, 27.0, 446.0, now);
        // 时薪 icon at (20, 439, 14): 12px text 2 chars = 12 + 18 wide, centred on 27.
        assert_eq!(
            tip(&w, now),
            Some((Rect::new(12.0, 407.0, 30.0, 25.0), "时薪".to_string()))
        );
        w.pointer(Pointer::Move, 144.4, 149.0, now);
        assert_eq!(tip(&w, now).unwrap().1, "午休 12:00–13:00");
        // The info icon follows the label: 20 + five characters at half of 14 + 8, so its centre is at 70.
        w.pointer(Pointer::Move, 70.0, 403.5, now);
        let (rect, text) = tip(&w, now).unwrap();
        assert_eq!(text, "排班日按满勤算，没上的已扣掉");
        assert!(rect.x >= 8.0 && rect.right() <= 352.0);
        w.pointer(Pointer::Leave, 0.0, 0.0, now);
        assert_eq!(tip(&w, now), None);

        // Mini: only the countdown has a tooltip.
        let mut w = Widget::new(
            Settings {
                is_expanded: false,
                ..settings
            },
            Box::new(Half),
            now,
        );
        w.pointer(Pointer::Move, 100.0, 142.0, now);
        assert_eq!(tip(&w, now).unwrap().1, "还得熬");
        w.pointer(Pointer::Move, 27.0, 446.0, now);
        assert_eq!(tip(&w, now), None);
    }

    #[test]
    fn a_resting_pointer_keeps_its_place_on_screen_when_the_view_grows() {
        // Tuesday 10:00, working. The pointer rests on the centre of "展开" (256, 128, 84×28).
        let at = |mono| Now {
            wall: DateTime {
                date: Date::new(2026, 11, 10),
                secs: 36000.0,
            },
            mono,
        };
        let settings = Settings {
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            is_expanded: false,
            ..Settings::default()
        };
        let mut w = Widget::new(settings, Box::new(Half), at(0.0));
        w.pointer(Pointer::Move, 300.0, 142.0, at(0.0));
        w.pointer(Pointer::Down, 300.0, 142.0, at(0.0));
        w.pointer(Pointer::Up, 300.0, 142.0, at(0.0));
        w.tick(at(0.6));
        // The window grew 304 upwards: the same spot is (300, 446), not its countdown at y 108.
        assert_eq!(w.scene(at(0.6)).height, 472.0);
        assert_eq!(tip(&w, at(0.6)), None);
        // Tooltips still follow a pointer that does move.
        w.pointer(Pointer::Move, 70.0, 403.5, at(0.6));
        assert_eq!(tip(&w, at(0.6)).unwrap().1, "排班日按满勤算，没上的已扣掉");
    }

    /// The clip of a wiped element and the rect of what it clips.
    fn wiped(s: &Scene, id: Id) -> (Option<Rect>, Option<Rect>) {
        let clip = s.find(id).find_map(|i| match i.kind {
            Kind::PushClip { rect, .. } => Some(rect),
            _ => None,
        });
        (clip, s.rect(id))
    }

    #[test]
    fn toggle_stays_pinned_and_switches_identity_halfway_in_both_directions() {
        let at = |mono| Now {
            wall: DateTime::new(2026, 11, 10, 10, 0, 0.0),
            mono,
        };
        for expanded in [false, true] {
            let mut w = Widget::new(
                Settings {
                    is_expanded: expanded,
                    ..Settings::default()
                },
                Box::new(Half),
                at(0.0),
            );
            let y = if expanded { 446.0 } else { 142.0 };
            w.pointer(Pointer::Down, 298.0, y, at(0.0));
            w.pointer(Pointer::Up, 298.0, y, at(0.0));
            for t in [0.0, 0.1, 0.249, 0.25, 0.4, 0.5] {
                let s = w.scene(at(t));
                let panel = if t < 0.25 { expanded } else { !expanded };
                let (id, other) = if panel {
                    (Id::MiniButton, Id::ExpandButton)
                } else {
                    (Id::ExpandButton, Id::MiniButton)
                };
                // The plate stays put; its labels roll inside a fixed clip just within the border.
                assert_eq!(
                    wiped(&s, id),
                    (
                        Some(Rect::new(257.0, s.height - 40.0 + 1.0, 82.0, 26.0)),
                        Some(Rect::new(256.0, s.height - 40.0, 84.0, 28.0))
                    )
                );
                // An opaque backing hides any lower-group text passing behind the button.
                assert!(matches!(s.find(id).next().map(|i| &i.kind),
                    Some(Kind::Fill { color, .. }) if color.a == 1.0));
                assert_eq!(s.find(other).count(), 0);
                // Ticket 23: the old label rolls out by 0.16 s and the new one rolls in from 0.12 s, each
                // with its icon; at both ends the one label is exactly 12px.
                let old = if expanded { "收起" } else { "展开" };
                let (label, icon) = if (t < 0.14) == (old == "展开") {
                    ("展开", crate::scene::Icon::Expand)
                } else {
                    ("收起", crate::scene::Icon::Collapse)
                };
                let labels: Vec<_> = s
                    .find(id)
                    .filter_map(|i| match &i.kind {
                        Kind::Text { text, size, .. } => Some((text.as_str(), *size)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(labels.len(), 1, "t={t}");
                assert_eq!(labels[0].0, label, "t={t}");
                if t == 0.0 || t == 0.5 {
                    assert_eq!(labels[0].1, 12.0, "t={t}");
                }
                assert!(s.find(id).any(|i| matches!(i.kind,
                    Kind::Icon { icon: drawn, .. } if drawn == icon)));
                // Clicking the pinned screen position during either half must not reverse the morph.
                if t > 0.0 && t < 0.5 {
                    w.pointer(Pointer::Down, 298.0, s.height - 26.0, at(t));
                    w.pointer(Pointer::Up, 298.0, s.height - 26.0, at(t));
                    assert_eq!(
                        w.view(),
                        if expanded {
                            super::View::Mini
                        } else {
                            super::View::Panel
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn one_view_only_bits_are_wiped_and_the_groups_ride_with_the_card() {
        let at = |mono| Now {
            wall: DateTime {
                date: Date::new(2026, 11, 10),
                secs: 36000.0,
            },
            mono,
        };
        let settings = |is_expanded| Settings {
            goal_name: "轻舟".into(),
            goal_amount: 2500.0,
            goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            is_expanded,
            ..Settings::default()
        };
        let press = |w: &mut Widget, x, y| {
            w.pointer(Pointer::Down, x, y, at(0.0));
            w.pointer(Pointer::Up, x, y, at(0.0));
        };
        let expand = Rect::new(256.0, 128.0, 84.0, 28.0);
        // The toggle's labels sit in a fixed clip just within its border (ticket 23).
        let within = |r: Rect| Some(Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0));
        let clip_of = |s: &Scene, id| wiped(s, id).0.map(|r| (r.x, r.w));

        // Collapse. At rest nothing is clipped; "↑ ¥0.xxxx/s" is 11 chars of 11.5px = 63.25 wide at 36.
        let mut w = Widget::new(settings(true), Box::new(Half), at(0.0));
        let s = w.scene(at(0.0));
        assert_eq!(clip_of(&s, Id::Speed), None);
        assert!(s.find(Id::Speed).count() == 1 && s.find(Id::ExpandButton).count() == 0);
        press(&mut w, 298.0, 446.0);
        // 0.125 s: power2.in(0.5) = 0.125 is wiped off the right; power3.inOut(0.25) = 1/32 of the way.
        let s = w.scene(at(0.125));
        let card = s.rect(Id::Card).unwrap();
        assert_eq!(card.x, 20.0 * 31.0 / 32.0);
        assert_eq!(clip_of(&s, Id::Speed), Some((card.x + 16.0, 63.25 * 0.875)));
        // "8.00h" right-aligned 16 inside the card: 5 chars of 11px.
        assert_eq!(
            clip_of(&s, Id::HoursTotal),
            Some((card.right() - 16.0 - 27.5, 27.5 * 0.875))
        );
        assert_eq!(s.find(Id::ExpandButton).count(), 0);
        // The lower group hangs from the card; the upper one has not moved.
        assert_eq!(s.rect(Id::WishIcon).unwrap().y, card.bottom() + 12.0);
        assert_eq!(s.rect(Id::MonthInfo).unwrap().y, card.bottom() + 96.5);
        assert_eq!(s.rect(Id::HourlyIcon).unwrap().y, card.bottom() + 139.0);
        assert_eq!(s.rect(Id::TimelineTrack).unwrap().y, 132.0);
        // 0.375 s: the panel's bits are gone; the toggle is fully drawn.
        let s = w.scene(at(0.375));
        for id in [Id::Speed, Id::HoursDone, Id::HoursTotal] {
            assert_eq!(s.find(id).count(), 0, "{id:?}");
        }
        let moving = Rect {
            y: s.height - 40.0,
            ..expand
        };
        assert_eq!(wiped(&s, Id::ExpandButton), (within(moving), Some(moving)));
        assert!(s.find(Id::Date).count() == 1 && s.find(Id::WishIcon).count() == 1);
        w.tick(at(0.5));
        let s = w.scene(at(0.5));
        assert_eq!(wiped(&s, Id::ExpandButton), (within(expand), Some(expand)));
        assert_eq!(s.find(Id::Date).count() + s.find(Id::WishIcon).count(), 0);

        // Expand: the toggle stays fully drawn; the panel's bits arrive from 0.25 s on power2.out.
        let mut w = Widget::new(settings(false), Box::new(Half), at(0.0));
        press(&mut w, 298.0, 142.0);
        let s = w.scene(at(0.1));
        let moving = Rect {
            y: s.height - 40.0,
            ..expand
        };
        assert_eq!(wiped(&s, Id::ExpandButton), (within(moving), Some(moving)));
        assert_eq!(s.find(Id::Speed).count(), 0);
        let s = w.scene(at(0.2));
        assert!(s.rect(Id::ExpandButton).is_some());
        let s = w.scene(at(0.375));
        assert_eq!(clip_of(&s, Id::HoursDone).unwrap().1, 27.5 * 0.875);
    }
}
