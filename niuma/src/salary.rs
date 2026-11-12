//! Core in the spec: salary arithmetic. Pure: no clock, no files, no window.

use std::collections::BTreeMap;

/// Calendar date in the user's local time zone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date {
    pub year: i32,
    /// 1–12.
    pub month: u8,
    /// 1–31.
    pub day: u8,
}

impl Date {
    pub const fn new(year: i32, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    /// Days since 1970-01-01, negative before it. Out-of-range month or day does not panic.
    pub fn to_days(self) -> i64 {
        let (m, d) = (self.month as i64, self.day as i64);
        let y = self.year as i64 - (m <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
    }

    /// Inverse of [`Date::to_days`].
    pub fn from_days(days: i64) -> Date {
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        Date {
            year: (yoe + era * 400 + (m <= 2) as i64) as i32,
            month: m as u8,
            day: (doy - (153 * mp + 2) / 5 + 1) as u8,
        }
    }

    /// 0 = Sunday … 6 = Saturday, the numbering the legacy settings file uses.
    pub fn weekday(self) -> u8 {
        (self.to_days() + 4).rem_euclid(7) as u8
    }
}

/// China's public holidays and make-up workdays, laid over the user's own schedule (ticket 25).
/// A holiday is never a workday; a make-up workday always is; any other day follows the schedule.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Holidays(BTreeMap<Date, Option<String>>);

impl Holidays {
    /// `Some(name)`: a holiday. `None`: a make-up workday. Replaces what the date had.
    pub fn set(&mut self, date: Date, holiday: Option<String>) {
        self.0.insert(date, holiday);
    }

    /// Lays `other` over this, date by date.
    // shortcut: an override can change a date but not take one out, add a way when a notice is ever withdrawn.
    pub fn extend(&mut self, other: Holidays) {
        self.0.extend(other.0);
    }

    /// Every date in order, with its holiday name (`None`: a make-up workday).
    pub fn days(&self) -> impl Iterator<Item = (Date, Option<&str>)> {
        self.0.iter().map(|(date, name)| (*date, name.as_deref()))
    }

    /// The name of the holiday on `date`.
    pub fn holiday(&self, date: Date) -> Option<&str> {
        self.0.get(&date)?.as_deref()
    }

    /// The reminder: days until the next holiday and its name, from three days before it. Nothing on a
    /// holiday itself.
    pub fn upcoming(&self, today: Date) -> Option<(u8, &str)> {
        if self.holiday(today).is_some() {
            return None;
        }
        (1..=3).find_map(|ahead| {
            let date = Date::from_days(today.to_days() + i64::from(ahead));
            Some((ahead, self.holiday(date)?))
        })
    }

    /// The last year the data knows: a notice covers one calendar year. `None` without data.
    pub fn last_year(&self) -> Option<i32> {
        self.0.keys().next_back().map(|date| date.year)
    }
}

/// A local instant: date plus seconds since local midnight, in `[0, 86400)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DateTime {
    pub date: Date,
    pub secs: f64,
}

impl DateTime {
    pub const fn new(year: i32, month: u8, day: u8, hour: u32, minute: u32, second: f64) -> DateTime {
        DateTime {
            date: Date::new(year, month, day),
            secs: (hour * 3600 + minute * 60) as f64 + second,
        }
    }
}

/// Seconds since midnight for `hour:minute`, the unit of the time-of-day settings.
pub const fn hm(hour: i32, minute: i32) -> i32 {
    hour * 3600 + minute * 60
}

/// The selectable pay tiers; arbitrary multipliers cannot be constructed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pay {
    Unpaid,
    X1,
    X1_25,
    X1_35,
    X1_5,
    X2,
    X3,
}

impl Pay {
    pub const fn multiplier(self) -> f64 {
        match self {
            Self::Unpaid => 0.0,
            Self::X1 => 1.0,
            Self::X1_25 => 1.25,
            Self::X1_35 => 1.35,
            Self::X1_5 => 1.5,
            Self::X2 => 2.0,
            Self::X3 => 3.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DayChangeKind {
    Work(Pay),
    Rest,
    NoMakeUp,
    // shortcut: scheduled-day early finishes use OffNow; revisit if the design specifies another form.
    OffNow,
}

/// The date is the key in [`Settings::day_changes`]; inserting replaces that date's old entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DayChange {
    pub kind: DayChangeKind,
    /// Seconds since midnight, including 24:00.
    pub off_at: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Overtime {
    pub date: Date,
    /// Seconds since midnight, in `[0, 86400)`.
    pub start: f64,
    pub pay: Pay,
}

/// The public holiday calendar, independent of the machine's location.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Calendar {
    #[default]
    CN,
    JP,
    None,
}

/// Everything the user can configure, plus remembered window state. Field for field the C# `AppSettings`
/// (the retired C# version's `Contracts.cs`), with `lunch_enabled` added.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub language: crate::strings::Language,
    pub calendar: Calendar,
    pub monthly_salary: f64,
    pub pay_days_per_month: f64,
    /// Times of day in seconds since midnight. A legacy file can hold anything, so these are not
    /// range-checked here; [`compute`] defends against bad values.
    pub work_start: i32,
    pub work_end: i32,
    pub lunch_start: i32,
    pub lunch_end: i32,
    /// New in the Rust version. Off: lunch has zero length and the state never becomes `LunchBreak`.
    pub lunch_enabled: bool,
    /// Indexed by [`Date::weekday`]: `[0]` is Sunday.
    pub work_days: [bool; 7],
    /// 大小周: on big weeks Saturday is a workday too.
    pub alternate_weeks: bool,
    /// Any date inside a big week.
    pub big_week_anchor: Date,
    pub goal_name: String,
    pub goal_amount: f64,
    pub goal_started_at: Option<DateTime>,
    /// Settled schedule savings plus closed overtime segments (or frozen on completion).
    pub goal_saved: f64,
    /// Completion stays latched until the wish name changes, including after a target increase.
    pub goal_completed: bool,
    pub last_open_date: Option<Date>,
    /// First day of the recorded month. None means attendance needs migration at settlement.
    pub attendance_month: Option<Date>,
    /// Completed attended days of attendance_month, excluding the current opened day.
    pub attended_days: u32,
    /// Exact missed workdays, oldest first; length and first entry are the pending count and start.
    pub pending_dates: Vec<Date>,
    pub day_changes: BTreeMap<Date, DayChange>,
    pub answered_off: Option<Date>,
    pub overtime: Option<Overtime>,
    pub overtime_day: Option<Date>,
    /// Shared date marker for the two completed-segment totals below.
    pub today_date: Option<Date>,
    pub today_extra: f64,
    pub today_unpaid_secs: f64,
    /// Uses attendance_month, as does month_unpaid_secs.
    pub month_extra: f64,
    pub month_unpaid_secs: f64,
    pub last_overtime_pay: Option<Pay>,
    pub last_rest_day_pay: Option<Pay>,
    pub auto_start: bool,
    pub topmost: bool,
    /// true = panel, false = mini.
    pub is_expanded: bool,
    /// Saved window positions, NaN = never saved. See [`crate::widget::Widget::moved`] for their meaning.
    pub mini_left: f64,
    pub mini_top: f64,
    pub panel_left: f64,
    pub panel_top: f64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: crate::strings::Language::default(),
            calendar: Calendar::default(),
            monthly_salary: 20000.0,
            pay_days_per_month: 24.0,
            work_start: hm(10, 30),
            work_end: hm(19, 0),
            lunch_start: hm(12, 0),
            lunch_end: hm(13, 30),
            lunch_enabled: true,
            work_days: [false, true, true, true, true, true, false],
            alternate_weeks: false,
            big_week_anchor: Date::new(2026, 11, 2),
            goal_name: String::new(),
            goal_amount: 0.0,
            goal_started_at: None,
            goal_saved: 0.0,
            goal_completed: false,
            last_open_date: None,
            attendance_month: None,
            attended_days: 0,
            pending_dates: Vec::new(),
            day_changes: BTreeMap::new(),
            answered_off: None,
            overtime: None,
            overtime_day: None,
            today_date: None,
            today_extra: 0.0,
            today_unpaid_secs: 0.0,
            month_extra: 0.0,
            month_unpaid_secs: 0.0,
            last_overtime_pay: None,
            last_rest_day_pay: None,
            auto_start: false,
            topmost: true,
            is_expanded: false,
            mini_left: f64::NAN,
            mini_top: f64::NAN,
            panel_left: f64::NAN,
            panel_top: f64::NAN,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WorkState {
    BeforeWork,
    Working,
    LunchBreak,
    AfterWork,
    #[default]
    DayOff,
}

/// What the dashboard shows at one instant. All money in yuan, all durations in seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Snapshot {
    pub now: DateTime,
    pub state: WorkState,
    pub is_workday: bool,
    /// 今日满勤, 0 on a day off.
    pub daily_full: f64,
    /// 时薪.
    pub hourly_rate: f64,
    /// Current schedule or overtime earnings per second.
    pub rate_per_second: f64,
    pub multiplier: f64,
    pub overtime: bool,
    pub unpaid: bool,
    pub unpaid_secs_today: f64,
    pub unpaid_money_today: f64,
    pub month_unpaid_secs: f64,
    /// 今日已赚.
    pub earned_today: f64,
    pub worked_hours: f64,
    /// Paid hours in a full day, lunch excluded.
    pub total_hours: f64,
    /// `worked_hours / total_hours`, in `[0, 1]`.
    pub progress: f64,
    /// Before work: until start. Working or at lunch: until end. Otherwise 0.
    pub countdown_secs: f64,
    /// Recorded attendance pay plus this month's extra pay and `earned_today`.
    pub month_total: f64,
    /// Savings since the wish was created, including today's portion, frozen on completion.
    pub goal_saved: f64,
    pub pending_days: u32,
    /// `Settings::goal_amount`, or 0 when that is not finite.
    pub goal_amount: f64,
    /// Working time still needed to reach the goal, never negative.
    pub goal_remaining_secs: f64,
    pub goal_reached: bool,
}

/// Settings + instant → snapshot.
///
/// The semantics are the retired C# version's `SalaryEngine.Compute` line for line,
/// including what it returns early for an invalid schedule and how it treats non-finite or negative
/// numbers. It never panics. Differences from the C# version:
/// - `lunch_enabled == false` is handled exactly like an invalid lunch range: zero-length lunch.
/// - Time is in seconds instead of ticks. `countdown_secs` and `goal_remaining_secs` keep fractions.
/// - Attendance and wish savings follow ticket 26; missing attendance uses past workdays until settled.
/// - The goal name is not copied into the snapshot; read it from the settings.
pub fn compute(settings: &Settings, now: DateTime) -> Snapshot {
    compute_with(settings, &Holidays::default(), now)
}

/// [`compute`] with the public holidays laid over the schedule: everything that counts workdays (the
/// state, today's pay, the month total) follows [`Holidays`].
pub fn compute_with(settings: &Settings, holidays: &Holidays, now: DateTime) -> Snapshot {
    let goal_amount = if settings.goal_amount.is_finite() {
        settings.goal_amount
    } else {
        0.0
    };
    let has_goal = !settings.goal_name.is_empty() && settings.goal_started_at.is_some();
    let saved = if has_goal {
        non_negative_finite(settings.goal_saved)
    } else {
        0.0
    };
    let anchor_monday = monday(settings.big_week_anchor);
    let mut result = Snapshot {
        now,
        state: WorkState::DayOff,
        is_workday: is_workday(settings, holidays, now.date, anchor_monday),
        daily_full: 0.0,
        hourly_rate: 0.0,
        rate_per_second: 0.0,
        multiplier: 0.0,
        overtime: false,
        unpaid: false,
        unpaid_secs_today: 0.0,
        unpaid_money_today: 0.0,
        month_unpaid_secs: 0.0,
        earned_today: 0.0,
        worked_hours: 0.0,
        total_hours: 0.0,
        progress: 0.0,
        countdown_secs: 0.0,
        month_total: 0.0,
        goal_saved: saved,
        pending_days: settings.pending_dates.len().min(u32::MAX as usize) as u32,
        goal_amount,
        goal_remaining_secs: 0.0,
        goal_reached: has_goal && saved >= goal_amount,
    };

    let start = f64::from(settings.work_start);
    let end = f64::from(settings.work_end);
    if start < 0.0 || end > 86400.0 || end <= start || !now.secs.is_finite() {
        return result;
    }

    let mut lunch_start = f64::from(settings.lunch_start);
    let mut lunch_end = f64::from(settings.lunch_end);
    if !settings.lunch_enabled || lunch_start < start || lunch_end > end || lunch_end <= lunch_start {
        lunch_start = start;
        lunch_end = start;
    }

    let total_hours = (end - start - (lunch_end - lunch_start)) / 3600.0;
    let daily_full = non_negative_finite(settings.monthly_salary) / settings.pay_days_per_month;
    if total_hours <= 0.0
        || !settings.pay_days_per_month.is_finite()
        || settings.pay_days_per_month <= 0.0
        || !daily_full.is_finite()
        || !(daily_full / total_hours).is_finite()
    {
        return result;
    }

    result.total_hours = total_hours;
    result.hourly_rate = daily_full / total_hours;
    let change = settings.day_changes.get(&now.date);
    let schedule_pay = match change.map(|change| change.kind) {
        Some(DayChangeKind::Work(pay)) => pay,
        _ => Pay::X1,
    };
    let end = change
        .and_then(|change| change.off_at)
        .map_or(end, |off| f64::from(off).clamp(start, end));
    let full_hours = paid_hours(end, start, end, lunch_start, lunch_end);
    result.daily_full = if result.is_workday {
        non_negative_finite(full_hours * result.hourly_rate * schedule_pay.multiplier())
    } else {
        0.0
    };
    let time = now.secs;
    if result.is_workday {
        result.multiplier = schedule_pay.multiplier();
        result.state = if time < start {
            WorkState::BeforeWork
        } else if time >= end {
            WorkState::AfterWork
        } else if time >= lunch_start && time < lunch_end {
            WorkState::LunchBreak
        } else {
            WorkState::Working
        };
        result.worked_hours = paid_hours(time, start, end, lunch_start, lunch_end);
        result.earned_today = result.daily_full.min(non_negative_finite(
            result.worked_hours * result.hourly_rate * schedule_pay.multiplier(),
        ));
        if schedule_pay == Pay::Unpaid {
            result.unpaid_secs_today = result.worked_hours * 3600.0;
            result.unpaid = result.state == WorkState::Working;
        }
        result.progress = result.worked_hours / total_hours;
        result.countdown_secs = match result.state {
            WorkState::BeforeWork => start - time,
            WorkState::Working | WorkState::LunchBreak => end - time,
            _ => 0.0,
        };
    }

    result.rate_per_second = if result.state == WorkState::Working {
        result.hourly_rate * result.multiplier / 3600.0
    } else {
        0.0
    };
    let schedule_earned = result.earned_today;
    if settings.today_date == Some(now.date) {
        result.earned_today += non_negative_finite(settings.today_extra);
        result.unpaid_secs_today += non_negative_finite(settings.today_unpaid_secs);
    }
    let segment = settings.overtime.filter(|segment| {
        segment.date == now.date && segment.start.is_finite() && (0.0..86400.0).contains(&segment.start)
    });
    if let Some(segment) = segment {
        let elapsed = (time.min(86400.0) - segment.start).max(0.0);
        result.overtime = time >= segment.start && time < 86400.0;
        result.multiplier = segment.pay.multiplier();
        result.unpaid = result.overtime && segment.pay == Pay::Unpaid;
        result.earned_today += non_negative_finite(elapsed / 3600.0 * result.hourly_rate * result.multiplier);
        if segment.pay == Pay::Unpaid {
            result.unpaid_secs_today += elapsed;
        }
        result.rate_per_second = if result.overtime {
            non_negative_finite(result.hourly_rate * result.multiplier / 3600.0)
        } else {
            0.0
        };
    }
    result.unpaid_money_today = non_negative_finite(result.unpaid_secs_today / 3600.0 * result.hourly_rate);
    result.month_unpaid_secs = result.unpaid_secs_today
        + if settings.attendance_month == Some(month_start(now.date)) {
            non_negative_finite(settings.month_unpaid_secs)
        } else {
            0.0
        };
    let past_workdays = (1..now.date.day)
        .filter(|&day| {
            let date = Date::new(now.date.year, now.date.month, day);
            is_workday(settings, holidays, date, anchor_monday)
        })
        .count();
    let attended = match settings.attendance_month {
        None => past_workdays as u32,
        Some(month) if month == month_start(now.date) => settings.attended_days,
        Some(_) => 0,
    };
    let month_extra = if settings.attendance_month == Some(month_start(now.date)) {
        non_negative_finite(settings.month_extra)
    } else {
        0.0
    };
    result.earned_today = non_negative_finite(result.earned_today);
    result.month_total = non_negative_finite(daily_full * f64::from(attended) + month_extra + result.earned_today);
    let Some(created) = settings.goal_started_at.filter(|_| !settings.goal_name.is_empty()) else {
        result.goal_saved = 0.0;
        return result;
    };
    if !settings.goal_completed && now.date >= created.date {
        let baseline = if now.date == created.date {
            result.daily_full.min(non_negative_finite(
                paid_hours(created.secs, start, end, lunch_start, lunch_end)
                    * result.hourly_rate
                    * schedule_pay.multiplier(),
            ))
        } else {
            0.0
        };
        let live_overtime = segment.map_or(0.0, |segment| {
            overtime_wish_pay(settings, segment, time.min(86400.0), result.hourly_rate)
        });
        result.goal_saved = (result.goal_saved + (schedule_earned - baseline).max(0.0) + live_overtime)
            .min(result.goal_saved.max(goal_amount));
    }
    result.goal_reached = result.goal_saved >= result.goal_amount;
    if !result.goal_reached && result.hourly_rate > 0.0 {
        let remaining = (result.goal_amount - result.goal_saved).max(0.0) / result.hourly_rate * 3600.0;
        // Preserve the C# TimeSpan overflow guard while keeping fractional seconds.
        if remaining.is_finite() && remaining < i64::MAX as f64 / 10_000_000.0 {
            result.goal_remaining_secs = remaining;
        }
    }
    result
}

fn month_start(date: Date) -> Date {
    Date::new(date.year, date.month, 1)
}

fn paid_hours(time: f64, start: f64, end: f64, lunch_start: f64, lunch_end: f64) -> f64 {
    let time = time.min(end);
    let elapsed = (time.min(end) - start).max(0.0);
    let lunch_elapsed = (time.min(lunch_end) - lunch_start).max(0.0);
    (elapsed - lunch_elapsed).max(0.0) / 3600.0
}

/// The part of this segment earned after the wish was created; closed segments are banked once.
fn overtime_wish_pay(settings: &Settings, segment: Overtime, end: f64, hourly_rate: f64) -> f64 {
    let Some(created) = settings.goal_started_at.filter(|_| !settings.goal_name.is_empty()) else {
        return 0.0;
    };
    if settings.goal_completed || created.date > segment.date {
        return 0.0;
    }
    let start = if created.date == segment.date {
        segment.start.max(created.secs)
    } else {
        segment.start
    };
    non_negative_finite((end - start).max(0.0) / 3600.0 * hourly_rate * segment.pay.multiplier())
}

/// Stops a segment at `at`, capped at its own midnight, and banks its completed earnings.
/// A segment dated after `at` is discarded. Invalid instants leave settings unchanged.
pub fn stop_overtime(settings: &mut Settings, holidays: &Holidays, at: DateTime) -> bool {
    if !valid_instant(at) && !(at.secs == 86400.0 && valid_instant(DateTime { secs: 0.0, ..at })) {
        return false;
    }
    let Some(segment) = settings.overtime else {
        return false;
    };
    if segment.date > at.date
        || !valid_instant(DateTime {
            date: segment.date,
            secs: segment.start,
        })
    {
        return discard_overtime(settings);
    }
    let end = DateTime {
        date: segment.date,
        secs: if segment.date < at.date { 86400.0 } else { at.secs },
    };
    let snapshot = compute_with(settings, holidays, end);
    let elapsed = (end.secs - segment.start).max(0.0);
    if !settings.goal_completed {
        if snapshot.goal_reached {
            settings.goal_saved = snapshot.goal_saved;
            settings.goal_completed = true;
        } else {
            settings.goal_saved += overtime_wish_pay(settings, segment, end.secs, snapshot.hourly_rate);
        }
    }
    if settings.today_date != Some(segment.date) {
        settings.today_date = Some(segment.date);
        settings.today_extra = 0.0;
        settings.today_unpaid_secs = 0.0;
    }
    if segment.pay == Pay::Unpaid {
        settings.today_unpaid_secs += elapsed;
    } else {
        settings.today_extra += non_negative_finite(elapsed / 3600.0 * snapshot.hourly_rate * segment.pay.multiplier());
    }
    settings.overtime = None;
    true
}

/// Startup recovery: an unfinished segment contributes no money or unpaid time.
pub fn discard_overtime(settings: &mut Settings) -> bool {
    settings.overtime.take().is_some()
}

/// Answers with a pay tier or `None` (off work). All timing and continuity come from the caller.
pub fn answer_still_working(
    settings: &mut Settings,
    holidays: &Holidays,
    answer: Option<Pay>,
    now: DateTime,
    open_since_before_end: bool,
) -> bool {
    if !valid_instant(now) {
        return false;
    }
    let Some(pay) = answer else {
        let stopped = stop_overtime(settings, holidays, now);
        let changed = settings.answered_off != Some(now.date);
        settings.answered_off = Some(now.date);
        return stopped || changed;
    };
    if settings.overtime.is_some_and(|segment| segment.date == now.date) {
        return change_pay(settings, holidays, pay, now);
    }
    let snapshot = compute_with(settings, holidays, now);
    if snapshot.total_hours <= 0.0 {
        return false;
    }
    let change = settings.day_changes.get(&now.date).copied();
    let end = change.and_then(|change| change.off_at).unwrap_or(settings.work_end);
    if now.secs < f64::from(end) {
        if matches!(change.map(|change| change.kind), Some(DayChangeKind::Work(_))) {
            return change_pay(settings, holidays, pay, now);
        }
        if snapshot.is_workday {
            return false;
        }
        let next = DayChange {
            kind: DayChangeKind::Work(pay),
            off_at: None,
        };
        let changed = settings.day_changes.insert(now.date, next) != Some(next)
            || settings.answered_off.is_some()
            || settings.last_rest_day_pay != Some(pay);
        settings.answered_off = None;
        settings.last_rest_day_pay = Some(pay);
        return changed;
    }
    let start = if snapshot.is_workday
        && settings.overtime_day != Some(now.date)
        && open_since_before_end
        && change.and_then(|change| change.off_at).is_none()
    {
        f64::from(settings.work_end)
    } else {
        now.secs
    };
    stop_overtime(settings, holidays, now);
    settings.overtime = Some(Overtime {
        date: now.date,
        start,
        pay,
    });
    settings.overtime_day = Some(now.date);
    settings.answered_off = None;
    if snapshot.is_workday {
        settings.last_overtime_pay = Some(pay);
    } else {
        settings.last_rest_day_pay = Some(pay);
    }
    true
}

/// Reprices the entire current segment or rest-day schedule, preserving its start and early finish.
pub fn change_pay(settings: &mut Settings, holidays: &Holidays, pay: Pay, now: DateTime) -> bool {
    if !valid_instant(now) {
        return false;
    }
    if let Some(segment) = settings.overtime.filter(|segment| segment.date == now.date) {
        let last_pay = if is_workday(settings, holidays, now.date, monday(settings.big_week_anchor)) {
            &mut settings.last_overtime_pay
        } else {
            &mut settings.last_rest_day_pay
        };
        let changed = segment.pay != pay || *last_pay != Some(pay);
        *last_pay = Some(pay);
        settings.overtime = Some(Overtime { pay, ..segment });
        return changed;
    }
    if let Some(change) = settings.day_changes.get_mut(&now.date)
        && matches!(change.kind, DayChangeKind::Work(_))
    {
        let changed = change.kind != DayChangeKind::Work(pay) || settings.last_rest_day_pay != Some(pay);
        change.kind = DayChangeKind::Work(pay);
        settings.last_rest_day_pay = Some(pay);
        return changed;
    }
    false
}

/// Makes today a rest day; completed overtime remains in today's separate ledger.
pub fn rest_today(settings: &mut Settings, holidays: &Holidays, now: DateTime) -> bool {
    if !valid_instant(now) {
        return false;
    }
    let stopped = stop_overtime(settings, holidays, now);
    let change = DayChange {
        kind: DayChangeKind::Rest,
        off_at: None,
    };
    let previous = settings.day_changes.insert(now.date, change);
    stopped || previous != Some(change)
}

/// Ends today's schedule now (at lunch start during lunch), retaining a rest-day pay choice.
pub fn off_now(settings: &mut Settings, holidays: &Holidays, now: DateTime) -> bool {
    if !valid_instant(now) {
        return false;
    }
    let snapshot = compute_with(settings, holidays, now);
    if !matches!(snapshot.state, WorkState::Working | WorkState::LunchBreak) || snapshot.overtime {
        return false;
    }
    // shortcut: early finishes keep whole seconds; use fractional OffAt if subsecond precision is needed.
    let off_at = if snapshot.state == WorkState::LunchBreak {
        settings.lunch_start
    } else {
        now.secs as i32
    };
    let kind = match settings.day_changes.get(&now.date).map(|change| change.kind) {
        Some(DayChangeKind::Work(pay)) => DayChangeKind::Work(pay),
        _ => DayChangeKind::OffNow,
    };
    settings.day_changes.insert(
        now.date,
        DayChange {
            kind,
            off_at: Some(off_at),
        },
    );
    true
}

/// Undoes the early finish first, then today's change; closes overtime without erasing finished segments.
pub fn undo_last(settings: &mut Settings, holidays: &Holidays, now: DateTime) -> bool {
    if !valid_instant(now) {
        return false;
    }
    let stopped = stop_overtime(settings, holidays, now);
    let Some(change) = settings.day_changes.get(&now.date).copied() else {
        return stopped;
    };
    if change.off_at.is_some() && change.kind != DayChangeKind::OffNow {
        settings
            .day_changes
            .insert(now.date, DayChange { off_at: None, ..change });
    } else {
        settings.day_changes.remove(&now.date);
    }
    true
}

fn valid_instant(now: DateTime) -> bool {
    (1..=9999).contains(&now.date.year)
        && Date::from_days(now.date.to_days()) == now.date
        && now.secs.is_finite()
        && (0.0..86400.0).contains(&now.secs)
}

/// Transient prompt history supplied by the caller, never written to settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PromptContext {
    pub window_visible: bool,
    pub open_since_before_end: bool,
    pub visible_at_end: bool,
    /// Reset after accepting rest-day schedule work, allowing the separate end-of-day prompt (R20).
    pub asked_today: bool,
    pub make_up_asked: bool,
    pub unlocked_after_stop: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prompt {
    None,
    StillWorking,
    MakeUp,
}

/// Whether to jump now, and which card takes priority. Does not record that the card was shown.
pub fn prompt(settings: &Settings, holidays: &Holidays, now: DateTime, ctx: PromptContext) -> Prompt {
    if !ctx.window_visible || !valid_instant(now) || settings.answered_off == Some(now.date) {
        return Prompt::None;
    }
    let change = settings.day_changes.get(&now.date);
    if change.is_some_and(|change| change.kind == DayChangeKind::Rest || change.off_at.is_some()) {
        return Prompt::None;
    }
    let snapshot = compute_with(settings, holidays, now);
    if snapshot.total_hours <= 0.0
        || snapshot.overtime
        || (snapshot.is_workday && now.secs < f64::from(settings.work_end))
    {
        return Prompt::None;
    }
    let tomorrow = Date::from_days(now.date.to_days() + 1);
    if snapshot.is_workday
        && ctx.open_since_before_end
        && ctx.visible_at_end
        && !ctx.make_up_asked
        && holidays.0.get(&tomorrow) == Some(&None)
        && !weekly_workday(settings, tomorrow, monday(settings.big_week_anchor))
        && !settings.day_changes.contains_key(&tomorrow)
    {
        return Prompt::MakeUp;
    }
    if ctx.unlocked_after_stop || !ctx.asked_today {
        Prompt::StillWorking
    } else {
        Prompt::None
    }
}

/// Answers tomorrow's make-up question. Acceptance uses the calendar without another stored entry.
pub fn answer_make_up(settings: &mut Settings, holidays: &Holidays, works: bool, now: DateTime) -> bool {
    if works || !valid_instant(now) {
        return false;
    }
    let tomorrow = Date::from_days(now.date.to_days() + 1);
    if !valid_instant(DateTime {
        date: tomorrow,
        secs: 0.0,
    }) || holidays.0.get(&tomorrow) != Some(&None)
        || weekly_workday(settings, tomorrow, monday(settings.big_week_anchor))
    {
        return false;
    }
    let change = DayChange {
        kind: DayChangeKind::NoMakeUp,
        off_at: None,
    };
    settings.day_changes.insert(tomorrow, change) != Some(change)
}

/// Records today's opening, settling the previous opened day and queuing entirely missed workdays.
/// Call before computing a snapshot. Returns whether the caller should persist settings.
/// Missing attendance is initialized from this month's past scheduled days. Same-day calls and
/// invalid dates leave settings unchanged. Backwards dates discard overtime but return false (R40).
/// Startup callers must discard unfinished overtime before settling; live midnight crossings close it.
pub fn settle(settings: &mut Settings, holidays: &Holidays, now: DateTime) -> bool {
    if !valid_instant(now)
        || settings
            .last_open_date
            .is_some_and(|last| !valid_instant(DateTime { date: last, secs: 0.0 }))
    {
        return false;
    }
    if settings.last_open_date.is_some_and(|last| last > now.date) {
        discard_overtime(settings);
        return false;
    }
    if settings.last_open_date == Some(now.date) && settings.attendance_month.is_some() {
        return false;
    }
    if settings.overtime.is_some_and(|segment| segment.date < now.date) {
        stop_overtime(settings, holidays, now);
    }
    let month = month_start(now.date);
    let anchor = monday(settings.big_week_anchor);
    let migrating = settings.attendance_month.is_none();
    match settings.attendance_month {
        None => {
            settings.attended_days = (1..now.date.day)
                .filter(|&day| {
                    let date = Date { day, ..month };
                    !settings.day_changes.contains_key(&date) && is_workday(settings, holidays, date, anchor)
                })
                .count() as u32;
        }
        Some(previous) if previous != month => settings.attended_days = 0,
        Some(_) => {}
    }
    if settings.attendance_month != Some(month) {
        settings.month_extra = 0.0;
        settings.month_unpaid_secs = 0.0;
    }
    settings.attendance_month = Some(month);
    if let Some(last) = settings.last_open_date.filter(|last| *last < now.date) {
        let end = compute_with(
            settings,
            holidays,
            DateTime {
                date: last,
                secs: 86400.0,
            },
        );
        settings.goal_saved = end.goal_saved;
        settings.goal_completed |= end.goal_reached;
        if last >= month {
            if end.is_workday && !settings.day_changes.contains_key(&last) {
                if !migrating {
                    settings.attended_days = settings.attended_days.saturating_add(1);
                }
            } else {
                settings.month_extra += end.daily_full;
            }
            if settings.today_date == Some(last) {
                settings.month_extra += non_negative_finite(settings.today_extra);
                settings.month_unpaid_secs += non_negative_finite(settings.today_unpaid_secs);
            }
            if settings
                .day_changes
                .get(&last)
                .is_some_and(|change| change.kind == DayChangeKind::Work(Pay::Unpaid))
            {
                settings.month_unpaid_secs += end.worked_hours * 3600.0;
            }
        }
        for day in last.to_days() + 1..now.date.to_days() {
            let date = Date::from_days(day);
            if !migrating && is_workday(settings, holidays, date, anchor) {
                settings.pending_dates.push(date);
            }
        }
    }
    settings.day_changes.retain(|date, _| *date >= now.date);
    if settings.answered_off != Some(now.date) {
        settings.answered_off = None;
    }
    if settings.overtime_day != Some(now.date) {
        settings.overtime_day = None;
    }
    if settings.today_date != Some(now.date) {
        settings.today_date = None;
        settings.today_extra = 0.0;
        settings.today_unpaid_secs = 0.0;
    }
    settings.last_open_date = Some(now.date);
    true
}

/// The requested attendance count or supplied instant was invalid. No settings were changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InvalidAttendance;

/// Settles first, then credits the most recent `days` pending workdays and clears the entire queue.
/// Returns whether settings changed. An out-of-range answer never partially mutates settings.
pub fn answer_attendance(
    settings: &mut Settings,
    holidays: &Holidays,
    days: u32,
    now: DateTime,
) -> Result<bool, InvalidAttendance> {
    if !valid_instant(now) || settings.last_open_date.is_some_and(|last| last > now.date) {
        return Err(InvalidAttendance);
    }
    let mut next = settings.clone();
    let mut changed = settle(&mut next, holidays, now);
    if days as usize > next.pending_dates.len() {
        return Err(InvalidAttendance);
    }
    // shortcut: an aggregate answer credits the most recent n pending dates; ask per date if needed.
    let first = next.pending_dates.len() - days as usize;
    for index in first..next.pending_dates.len() {
        let date = next.pending_dates[index];
        if month_start(date) == month_start(now.date) {
            next.attended_days = next.attended_days.saturating_add(1);
        }
        if next.goal_started_at.is_some_and(|created| date >= created.date) && !next.goal_completed {
            // Pending dates record ordinary attendance, regardless of later calendar or schedule edits.
            let mut ordinary = next.clone();
            ordinary.day_changes.insert(
                date,
                DayChange {
                    kind: DayChangeKind::Work(Pay::X1),
                    off_at: None,
                },
            );
            ordinary.overtime = None;
            ordinary.today_date = None;
            let end = compute_with(&ordinary, holidays, DateTime { date, secs: 86400.0 });
            next.goal_saved = end.goal_saved;
            next.goal_completed |= end.goal_reached;
        }
    }
    changed |= !next.pending_dates.is_empty();
    next.pending_dates.clear();
    *settings = next;
    Ok(changed)
}

/// Applies a saved wish edit. A new name resets savings at `now`; clearing it removes the record.
/// Amount-only changes retain savings and creation time. Reaching either target freezes savings.
/// The caller settles the old settings before editing. Invalid instants leave the edit untouched.
pub fn change_wish(old: &Settings, new: &mut Settings, holidays: &Holidays, now: DateTime) {
    if !valid_instant(now) {
        return;
    }
    if new.goal_name.is_empty() {
        new.goal_amount = 0.0;
        new.goal_started_at = None;
        new.goal_saved = 0.0;
        new.goal_completed = false;
    } else if new.goal_name != old.goal_name {
        new.goal_started_at = Some(now);
        new.goal_saved = 0.0;
        new.goal_completed = new.goal_amount <= 0.0;
    } else {
        let previous = compute_with(old, holidays, now);
        new.goal_started_at = old.goal_started_at;
        new.goal_saved = old.goal_saved;
        new.goal_completed = old.goal_completed;
        if old.goal_started_at.is_some() && (previous.goal_reached || previous.goal_saved >= new.goal_amount) {
            new.goal_saved = previous.goal_saved;
            new.goal_completed = true;
        }
    }
}

fn monday(date: Date) -> i64 {
    date.to_days() - i64::from((date.weekday() + 6) % 7)
}

fn is_workday(settings: &Settings, holidays: &Holidays, date: Date, anchor_monday: i64) -> bool {
    if let Some(change) = settings.day_changes.get(&date) {
        match change.kind {
            DayChangeKind::Work(_) => return true,
            DayChangeKind::Rest | DayChangeKind::NoMakeUp => return false,
            DayChangeKind::OffNow => {}
        }
    }
    if let Some(day) = holidays.0.get(&date) {
        return day.is_none();
    }
    weekly_workday(settings, date, anchor_monday)
}

fn weekly_workday(settings: &Settings, date: Date, anchor_monday: i64) -> bool {
    settings.work_days[usize::from(date.weekday())]
        || (settings.alternate_weeks && date.weekday() == 6 && ((monday(date) - anchor_monday) / 7) % 2 == 0)
}

fn non_negative_finite(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 { value } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::Date;

    #[test]
    fn date_round_trips_and_knows_weekdays() {
        assert_eq!(Date::new(1970, 1, 1).to_days(), 0);
        assert_eq!(Date::new(2026, 11, 10).weekday(), 2); // a Tuesday, per the prototype's "2026.11.10 周二"
        assert_eq!(Date::new(2026, 11, 2).weekday(), 1); // the default big-week anchor is a Monday
        for days in [-800_000, -1, 0, 59, 60, 11_016, 20_767, 800_000] {
            assert_eq!(Date::from_days(days).to_days(), days);
        }
        assert_eq!(
            Date::from_days(Date::new(2024, 2, 28).to_days() + 1),
            Date::new(2024, 2, 29)
        );
        assert_eq!(
            Date::from_days(Date::new(2026, 2, 28).to_days() + 1),
            Date::new(2026, 3, 1)
        );
    }
}
