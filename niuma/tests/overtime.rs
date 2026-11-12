//! Ticket 27: pay tiers, today's actions, settlement and prompt rules, using the design's case numbers.

use niuma::salary::{
    Date, DateTime, DayChange, DayChangeKind, Holidays, Overtime, Pay, Prompt, PromptContext, Settings, WorkState,
    answer_attendance, answer_make_up, answer_still_working, change_pay, compute_with, discard_overtime, hm, off_now,
    prompt, rest_today, settle, stop_overtime, undo_last,
};

// The design's 10:30–19:00 day, lunch 12:00–13:30: H = 100, D = 700, T = 7.
const H: f64 = 100.0;
const D: f64 = 7.0 * H;

fn settings() -> Settings {
    Settings {
        monthly_salary: D * 24.0,
        attendance_month: Some(Date::new(2026, 11, 1)),
        mini_left: 0.0,
        mini_top: 0.0,
        panel_left: 0.0,
        panel_top: 0.0,
        ..Settings::default()
    }
}

fn at(day: u8, hour: u32, minute: u32) -> DateTime {
    DateTime::new(2026, 11, day, hour, minute, 0.0)
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

fn answer(settings: &mut Settings, pay: Option<Pay>, now: DateTime, continuous: bool) -> bool {
    answer_still_working(settings, &Holidays::default(), pay, now, continuous)
}

fn snapshot(settings: &Settings, now: DateTime) -> niuma::salary::Snapshot {
    compute_with(settings, &Holidays::default(), now)
}

fn opened(now: DateTime) -> Settings {
    let mut settings = settings();
    assert!(settle(&mut settings, &Holidays::default(), now));
    settings
}

fn visible() -> PromptContext {
    PromptContext {
        window_visible: true,
        open_since_before_end: true,
        visible_at_end: true,
        ..PromptContext::default()
    }
}

fn card(settings: &Settings, now: DateTime, ctx: PromptContext) -> Prompt {
    prompt(settings, &Holidays::default(), now, ctx)
}

#[test]
fn pay_multipliers_match_the_selectable_tiers() {
    for (pay, multiplier) in [
        (Pay::Unpaid, 0.0),
        (Pay::X1, 1.0),
        (Pay::X1_25, 1.25),
        (Pay::X1_35, 1.35),
        (Pay::X1_5, 1.5),
        (Pay::X2, 2.0),
        (Pay::X3, 3.0),
    ] {
        assert_eq!(pay.multiplier(), multiplier);
    }
}

#[test]
fn day_changes_override_calendar_which_overrides_weekly_and_alternate_schedules() {
    for date in [Date::new(2026, 11, 11), Date::new(2026, 11, 14)] {
        for alternate_weeks in [false, true] {
            let mut settings = Settings {
                alternate_weeks,
                big_week_anchor: Date::new(2026, 11, 9),
                ..Settings::default()
            };
            for calendar in [None, Some(None), Some(Some("Holiday"))] {
                let mut holidays = Holidays::default();
                if let Some(name) = calendar {
                    holidays.set(date, name.map(str::to_string));
                }
                let expected = match calendar {
                    Some(name) => name.is_none(),
                    None => date.weekday() != 6 || alternate_weeks,
                };
                let at = DateTime {
                    date,
                    secs: f64::from(hm(15, 0)),
                };
                settings.day_changes.clear();
                assert_eq!(compute_with(&settings, &holidays, at).is_workday, expected);
                for (kind, workday) in [
                    (DayChangeKind::Work(Pay::X2), true),
                    (DayChangeKind::Work(Pay::Unpaid), true),
                    (DayChangeKind::Rest, false),
                    (DayChangeKind::NoMakeUp, false),
                    (DayChangeKind::OffNow, expected),
                ] {
                    settings.day_changes.insert(
                        date,
                        DayChange {
                            kind,
                            off_at: Some(hm(14, 0)),
                        },
                    );
                    assert_eq!(
                        compute_with(&settings, &holidays, at).is_workday,
                        workday,
                        "{date:?}, alternate={alternate_weeks}, calendar={calendar:?}, {kind:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_change_only_affects_its_own_date() {
    let date = Date::new(2026, 11, 11);
    let mut settings = Settings::default();
    settings.day_changes.insert(
        date,
        DayChange {
            kind: DayChangeKind::Rest,
            off_at: None,
        },
    );
    let holidays = Holidays::default();
    for (day, workday) in [(10, true), (11, false), (12, true)] {
        let at = DateTime::new(2026, 11, day, 15, 0, 0.0);
        assert_eq!(compute_with(&settings, &holidays, at).is_workday, workday);
    }
}

#[test]
fn case_1_ignoring_the_prompt_keeps_only_the_ordinary_day() {
    let s = snapshot(&settings(), at(11, 21, 0));
    assert_eq!(s.state, WorkState::AfterWork);
    near(s.earned_today, D);
    near(s.rate_per_second, 0.0);
    assert!(!s.overtime && !s.unpaid);
}

#[test]
fn case_2_two_hours_at_one_and_a_half_are_kept_after_answering_off() {
    let mut settings = settings();
    assert!(answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true));
    near(snapshot(&settings, at(11, 20, 0)).earned_today, D + 1.5 * H);
    assert!(answer(&mut settings, None, at(11, 21, 0), true));
    let s = snapshot(&settings, at(11, 23, 0));
    near(s.earned_today, D + 3.0 * H);
    near(s.month_total, D + 3.0 * H);
    near(settings.today_extra, 3.0 * H);
    assert_eq!(settings.answered_off, Some(at(11, 21, 0).date));
    assert!(settings.overtime.is_none());
    assert!(!answer(&mut settings, None, at(11, 23, 0), true));
}

#[test]
fn case_3_first_continuous_segment_backdates_to_nineteen() {
    let mut settings = settings();
    assert!(answer(&mut settings, Some(Pay::X1_5), at(11, 19, 40), true));
    assert_eq!(
        settings.overtime.map(|segment| segment.start),
        Some(f64::from(hm(19, 0)))
    );
    let s = snapshot(&settings, at(11, 19, 40));
    near(s.earned_today, D + 40.0 / 60.0 * H * 1.5);
    near(s.rate_per_second, H * 1.5 / 3600.0);
    near(s.multiplier, 1.5);
    assert!(s.overtime && !s.unpaid);
}

#[test]
fn case_4_two_unpaid_overtime_hours_add_time_but_no_pay() {
    let mut settings = settings();
    settings.month_unpaid_secs = 1800.0;
    assert!(answer(&mut settings, Some(Pay::Unpaid), at(11, 19, 0), true));
    let s = snapshot(&settings, at(11, 21, 0));
    near(s.earned_today, D);
    near(s.rate_per_second, 0.0);
    near(s.multiplier, 0.0);
    near(s.unpaid_secs_today, 7200.0);
    near(s.unpaid_money_today, 2.0 * H);
    near(s.month_unpaid_secs, 9000.0);
    assert!(s.overtime && s.unpaid);
    assert!(stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 0)));
    let stopped = snapshot(&settings, at(11, 22, 0));
    near(stopped.unpaid_secs_today, 7200.0);
    near(stopped.unpaid_money_today, 2.0 * H);
    near(stopped.month_total, D);
    assert!(!stopped.overtime && !stopped.unpaid);
}

#[test]
fn case_5_rest_day_work_uses_the_schedule_and_double_rate() {
    let mut settings = settings();
    assert!(answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false));
    let before = snapshot(&settings, at(14, 10, 0));
    assert_eq!(before.state, WorkState::BeforeWork);
    near(before.earned_today, 0.0);
    near(before.rate_per_second, 0.0);
    let started = snapshot(&settings, at(14, 10, 30));
    assert_eq!(started.state, WorkState::Working);
    near(started.rate_per_second, 2.0 * H / 3600.0);
    near(started.hourly_rate, H);
    near(started.multiplier, 2.0);
    near(started.total_hours, 7.0);
    assert_eq!(settings.last_rest_day_pay, Some(Pay::X2));
    assert!(!started.overtime);
}

#[test]
fn case_6_rest_day_work_earns_double_the_day_without_attendance_credit() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    let s = snapshot(&settings, at(14, 22, 0));
    near(s.earned_today, 2.0 * D);
    near(s.daily_full, 2.0 * D);
    near(s.month_total, 2.0 * D);
    assert_eq!(settings.attended_days, 0);
}

#[test]
fn case_7_a_holiday_can_be_worked_at_triple_pay() {
    let mut settings = settings();
    let mut holidays = Holidays::default();
    let now = DateTime::new(2026, 10, 1, 10, 0, 0.0);
    holidays.set(now.date, Some("National Day".into()));
    assert!(answer_still_working(
        &mut settings,
        &holidays,
        Some(Pay::X3),
        now,
        false
    ));
    let s = compute_with(&settings, &holidays, DateTime::new(2026, 10, 1, 11, 30, 0.0));
    assert!(s.is_workday);
    near(s.multiplier, 3.0);
    near(s.earned_today, 3.0 * H);
    near(s.daily_full, 3.0 * D);
}

#[test]
fn case_8_ignoring_or_answering_off_on_a_rest_day_earns_nothing() {
    let mut settings = settings();
    near(snapshot(&settings, at(14, 14, 0)).earned_today, 0.0);
    assert!(answer(&mut settings, None, at(14, 14, 0), false));
    let s = snapshot(&settings, at(14, 20, 0));
    near(s.earned_today, 0.0);
    assert_eq!(s.state, WorkState::DayOff);
    assert_eq!(settings.answered_off, Some(at(14, 14, 0).date));
    assert!(settings.day_changes.is_empty());
}

#[test]
fn case_9_off_at_fifteen_keeps_three_hours_at_the_original_hourly_rate() {
    let mut settings = settings();
    assert!(off_now(&mut settings, &Holidays::default(), at(11, 15, 0)));
    for now in [at(11, 15, 0), at(11, 20, 0), at(11, 23, 59)] {
        let s = snapshot(&settings, now);
        near(s.earned_today, 3.0 * H);
        near(s.hourly_rate, H);
        near(s.rate_per_second, 0.0);
        assert_eq!(s.state, WorkState::AfterWork);
    }
}

#[test]
fn case_10_rest_today_clears_the_scheduled_day() {
    let mut settings = settings();
    assert!(rest_today(&mut settings, &Holidays::default(), at(11, 9, 0)));
    assert!(!rest_today(&mut settings, &Holidays::default(), at(11, 9, 0)));
    let s = snapshot(&settings, at(11, 20, 0));
    near(s.earned_today, 0.0);
    near(s.daily_full, 0.0);
    assert_eq!(s.state, WorkState::DayOff);
}

#[test]
fn case_16_lock_closes_a_segment_and_unlock_does_not_pay_the_gap() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
    assert!(stop_overtime(&mut settings, &Holidays::default(), at(11, 20, 0)));
    near(snapshot(&settings, at(11, 20, 30)).earned_today, D + 1.5 * H);
    assert!(answer(&mut settings, Some(Pay::X1_5), at(11, 20, 30), true));
    assert_eq!(
        settings.overtime.map(|segment| segment.start),
        Some(f64::from(hm(20, 30)))
    );
    stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 30));
    near(snapshot(&settings, at(11, 22, 0)).earned_today, D + 3.0 * H);
}

#[test]
fn case_17_a_segment_stops_at_its_own_midnight() {
    for pay in [Pay::X1_5, Pay::Unpaid] {
        let mut settings = settings();
        answer(&mut settings, Some(pay), at(11, 23, 0), false);
        near(snapshot(&settings, at(12, 2, 0)).earned_today, 0.0);
        assert!(!snapshot(&settings, at(12, 2, 0)).overtime);
        assert!(stop_overtime(&mut settings, &Holidays::default(), at(12, 2, 0)));
        assert_eq!(settings.today_date, Some(at(11, 23, 0).date));
        near(settings.today_extra, H * pay.multiplier());
        near(
            settings.today_unpaid_secs,
            if pay == Pay::Unpaid { 3600.0 } else { 0.0 },
        );
        near(snapshot(&settings, at(12, 2, 0)).earned_today, 0.0);
        assert!(settings.overtime.is_none());
    }
}

#[test]
fn case_18_startup_discards_an_unfinished_segment_without_credit() {
    for pay in [Pay::X1_5, Pay::Unpaid] {
        let mut settings = settings();
        answer(&mut settings, Some(pay), at(11, 19, 0), true);
        assert!(discard_overtime(&mut settings));
        assert!(!discard_overtime(&mut settings));
        near(settings.today_extra, 0.0);
        near(settings.today_unpaid_secs, 0.0);
        near(snapshot(&settings, at(11, 22, 0)).earned_today, D);
        assert!(answer(&mut settings, Some(pay), at(11, 22, 0), true));
        assert_eq!(
            settings.overtime.map(|segment| segment.start),
            Some(f64::from(hm(22, 0)))
        );
    }
}

#[test]
fn case_19_exit_banks_the_segment_once() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
    assert!(stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 0)));
    assert!(!stop_overtime(&mut settings, &Holidays::default(), at(11, 22, 0)));
    near(settings.today_extra, 3.0 * H);
    near(snapshot(&settings, at(11, 22, 0)).earned_today, D + 3.0 * H);
}

#[test]
fn case_20_changing_an_off_answer_still_backdates_the_first_segment() {
    let mut settings = settings();
    assert!(answer(&mut settings, None, at(11, 19, 0), true));
    assert!(answer(&mut settings, Some(Pay::X1_5), at(11, 19, 10), true));
    near(snapshot(&settings, at(11, 19, 10)).earned_today, D + H * 1.5 / 6.0);
    assert_eq!(settings.answered_off, None);
}

#[test]
fn case_20a_launching_at_twenty_two_does_not_backdate() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X1_5), at(11, 22, 0), false);
    near(snapshot(&settings, at(11, 22, 0)).earned_today, D);
    near(snapshot(&settings, at(11, 23, 0)).earned_today, D + H * 1.5);
}

#[test]
fn case_20b_overtime_after_an_early_finish_starts_at_the_answer() {
    let mut settings = settings();
    off_now(&mut settings, &Holidays::default(), at(11, 15, 0));
    assert!(answer(&mut settings, Some(Pay::X1_5), at(11, 17, 0), true));
    assert_eq!(
        settings.overtime.map(|segment| segment.start),
        Some(f64::from(hm(17, 0)))
    );
    let s = snapshot(&settings, at(11, 18, 0));
    near(s.earned_today, 3.0 * H + 1.5 * H);
    assert_eq!(s.state, WorkState::AfterWork);
    assert!(s.overtime);
}

#[test]
fn case_20c_changing_a_rest_day_off_answer_counts_from_schedule_start() {
    let mut settings = settings();
    answer(&mut settings, None, at(14, 10, 0), false);
    assert!(answer(&mut settings, Some(Pay::X2), at(14, 14, 0), false));
    near(snapshot(&settings, at(14, 14, 0)).earned_today, 2.0 * H * 2.0);
    assert_eq!(settings.answered_off, None);
    assert!(settings.overtime.is_none());
}

#[test]
fn case_21_rest_day_answer_after_schedule_end_pays_only_the_segment() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 20, 0), true);
    near(snapshot(&settings, at(14, 20, 0)).earned_today, 0.0);
    let s = snapshot(&settings, at(14, 21, 0));
    near(s.earned_today, 2.0 * H);
    near(s.rate_per_second, 2.0 * H / 3600.0);
    assert_eq!(s.state, WorkState::DayOff);
    assert!(s.overtime && !s.is_workday);
    assert_eq!(settings.last_rest_day_pay, Some(Pay::X2));
    assert_eq!(settings.last_overtime_pay, None);
}

#[test]
fn case_22_late_rest_day_answer_deliberately_includes_the_morning() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 14, 0), false);
    near(snapshot(&settings, at(14, 14, 0)).earned_today, 2.0 * H * 2.0);
    near(snapshot(&settings, at(14, 19, 0)).earned_today, 2.0 * D);
}

#[test]
fn case_23_unpaid_rest_day_work_counts_seven_hours_excluding_lunch() {
    let mut settings = settings();
    settings.month_unpaid_secs = 3600.0;
    answer(&mut settings, Some(Pay::Unpaid), at(14, 10, 0), false);
    assert!(!snapshot(&settings, at(14, 10, 0)).unpaid);
    let lunch = snapshot(&settings, at(14, 12, 30));
    assert!(!lunch.unpaid);
    near(lunch.unpaid_secs_today, 1.5 * 3600.0);
    let working = snapshot(&settings, at(14, 14, 0));
    assert!(working.unpaid);
    near(working.multiplier, 0.0);
    near(working.earned_today, 0.0);
    near(working.rate_per_second, 0.0);
    let ended = snapshot(&settings, at(14, 19, 0));
    near(ended.unpaid_secs_today, 7.0 * 3600.0);
    near(ended.unpaid_money_today, D);
    near(ended.month_unpaid_secs, 8.0 * 3600.0);
    assert!(!ended.unpaid);
}

#[test]
fn case_24_early_finish_keeps_the_rest_day_pay_tier() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    assert!(off_now(&mut settings, &Holidays::default(), at(14, 15, 0)));
    assert_eq!(
        settings.day_changes.get(&at(14, 15, 0).date),
        Some(&DayChange {
            kind: DayChangeKind::Work(Pay::X2),
            off_at: Some(hm(15, 0))
        })
    );
    let s = snapshot(&settings, at(14, 22, 0));
    near(s.earned_today, 3.0 * H * 2.0);
    near(s.hourly_rate, H);
    assert_eq!(s.state, WorkState::AfterWork);
}

#[test]
fn case_25_undo_drops_rest_day_schedule_pay_but_keeps_finished_segments() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    answer(&mut settings, Some(Pay::X1_5), at(14, 19, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(14, 20, 0));
    answer(&mut settings, Some(Pay::X2), at(14, 20, 30), true);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 21, 0)));
    near(snapshot(&settings, at(14, 21, 0)).earned_today, 1.5 * H + H);
    assert!(settings.day_changes.is_empty());
    assert!(settings.overtime.is_none());
    answer(&mut settings, Some(Pay::Unpaid), at(14, 21, 30), true);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 22, 0)));
    let s = snapshot(&settings, at(14, 22, 0));
    near(s.earned_today, 2.5 * H);
    near(s.unpaid_secs_today, 1800.0);
    assert!(!undo_last(&mut settings, &Holidays::default(), at(14, 22, 0)));
}

#[test]
fn case_26_undo_after_rest_today_recalculates_the_schedule() {
    let mut settings = settings();
    rest_today(&mut settings, &Holidays::default(), at(11, 9, 0));
    assert!(undo_last(&mut settings, &Holidays::default(), at(11, 15, 0)));
    near(snapshot(&settings, at(11, 15, 0)).earned_today, 3.0 * H);
    assert_eq!(snapshot(&settings, at(11, 15, 0)).state, WorkState::Working);
}

#[test]
fn case_34_wish_savings_include_only_overtime_after_wish_creation() {
    for (created, schedule, expected) in [
        (at(11, 18, 0), H, 3.0 * H),
        (at(11, 20, 0), 0.0, 1.5 * H),
        (at(11, 22, 0), 0.0, 0.0),
    ] {
        let mut settings = settings();
        settings.goal_name = "Wish".into();
        settings.goal_amount = 10000.0;
        settings.goal_started_at = Some(created);
        answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
        near(snapshot(&settings, at(11, 21, 0)).goal_saved, schedule + expected);
        stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 0));
        near(settings.goal_saved, expected);
        near(snapshot(&settings, at(11, 21, 0)).goal_saved, schedule + expected);
        answer(&mut settings, Some(Pay::X2), at(11, 22, 0), true);
        stop_overtime(&mut settings, &Holidays::default(), at(11, 23, 0));
        near(
            snapshot(&settings, at(11, 23, 0)).goal_saved,
            schedule + expected + 2.0 * H,
        );
    }
}

#[test]
fn case_35_completed_wish_freezes_while_overtime_still_increases_month_pay() {
    let mut settings = settings();
    settings.goal_name = "Wish".into();
    settings.goal_started_at = Some(at(11, 10, 0));
    settings.goal_amount = 800.0;
    answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
    near(snapshot(&settings, at(11, 20, 0)).goal_saved, 800.0);
    stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 0));
    assert!(settings.goal_completed);
    near(settings.goal_saved, 800.0);
    near(snapshot(&settings, at(11, 21, 0)).goal_saved, 800.0);
    answer(&mut settings, Some(Pay::X2), at(11, 22, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(11, 23, 0));
    let s = snapshot(&settings, at(11, 23, 0));
    near(s.goal_saved, 800.0);
    near(s.month_total, D + 3.0 * H + 2.0 * H);
}

#[test]
fn switching_segment_pay_reprices_the_whole_segment_without_closing_it() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
    assert!(answer(&mut settings, Some(Pay::Unpaid), at(11, 20, 0), true));
    near(settings.today_extra, 0.0);
    assert_eq!(
        settings.overtime.map(|segment| segment.start),
        Some(f64::from(hm(19, 0)))
    );
    let s = snapshot(&settings, at(11, 21, 0));
    near(s.earned_today, D);
    near(s.unpaid_secs_today, 7200.0);
    assert!(answer(&mut settings, Some(Pay::X2), at(11, 21, 0), true));
    near(settings.today_unpaid_secs, 0.0);
    let s = snapshot(&settings, at(11, 22, 0));
    near(s.earned_today, D + 6.0 * H);
    near(s.unpaid_secs_today, 0.0);
    near(s.rate_per_second, H * 2.0 / 3600.0);
    assert_eq!(settings.last_overtime_pay, Some(Pay::X2));
    assert_eq!(settings.last_rest_day_pay, None);
    assert_eq!(settings.today_date, None);
}

#[test]
fn changing_rest_day_schedule_pay_replaces_the_whole_day_without_a_segment() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    assert!(!answer(&mut settings, Some(Pay::X2), at(14, 11, 0), false));
    assert!(answer(&mut settings, Some(Pay::X1_5), at(14, 15, 0), false));
    near(snapshot(&settings, at(14, 15, 0)).earned_today, 3.0 * H * 1.5);
    assert!(answer(&mut settings, Some(Pay::Unpaid), at(14, 16, 0), false));
    let s = snapshot(&settings, at(14, 16, 0));
    near(s.earned_today, 0.0);
    near(s.unpaid_secs_today, 4.0 * 3600.0);
    assert!(s.unpaid && !s.overtime);
    assert_eq!(settings.last_rest_day_pay, Some(Pay::Unpaid));
    assert!(settings.overtime.is_none());
    assert!(answer(&mut settings, Some(Pay::X3), at(14, 19, 0), true));
    assert_eq!(settings.last_overtime_pay, Some(Pay::X3));
    assert_eq!(settings.last_rest_day_pay, Some(Pay::Unpaid));
}

#[test]
fn off_during_lunch_stops_at_lunch_start_without_later_lunch_subtraction() {
    for pay in [Pay::X2, Pay::Unpaid] {
        let mut settings = settings();
        answer(&mut settings, Some(pay), at(14, 10, 0), false);
        assert!(off_now(&mut settings, &Holidays::default(), at(14, 12, 30)));
        assert_eq!(settings.day_changes[&at(14, 12, 30).date].off_at, Some(hm(12, 0)));
        let s = snapshot(&settings, at(14, 20, 0));
        assert_eq!(s.state, WorkState::AfterWork);
        near(s.worked_hours, 1.5);
        near(s.earned_today, 1.5 * H * pay.multiplier());
        near(s.unpaid_secs_today, if pay == Pay::Unpaid { 5400.0 } else { 0.0 });
        assert!(!s.unpaid);
    }
    let mut settings = settings();
    assert!(off_now(&mut settings, &Holidays::default(), at(11, 11, 0)));
    near(snapshot(&settings, at(11, 22, 0)).earned_today, 0.5 * H);
}

#[test]
fn only_current_date_and_month_ledgers_enter_the_snapshot() {
    let mut settings = settings();
    settings.attended_days = 3;
    settings.month_extra = 250.0;
    settings.month_unpaid_secs = 100.0;
    settings.today_date = Some(at(11, 19, 0).date);
    settings.today_extra = 50.0;
    settings.today_unpaid_secs = 200.0;
    let s = snapshot(&settings, at(11, 22, 0));
    near(s.earned_today, D + 50.0);
    near(s.month_total, 4.0 * D + 300.0);
    near(s.month_unpaid_secs, 300.0);
    for date in [at(10, 19, 0).date, at(12, 19, 0).date] {
        settings.today_date = Some(date);
        settings.overtime = Some(Overtime {
            date,
            start: f64::from(hm(19, 0)),
            pay: Pay::X3,
        });
        let s = snapshot(&settings, at(11, 22, 0));
        near(s.earned_today, D);
        near(s.month_total, 4.0 * D + 250.0);
        near(s.month_unpaid_secs, 100.0);
        assert!(!s.overtime);
    }
    settings.attendance_month = Some(Date::new(2026, 10, 1));
    let s = snapshot(&settings, at(11, 22, 0));
    near(s.month_total, D);
    near(s.month_unpaid_secs, 0.0);
}

#[test]
fn closing_a_segment_resets_old_daily_ledgers_and_discards_future_dates() {
    let mut settings = settings();
    settings.today_date = Some(at(10, 19, 0).date);
    settings.today_extra = 999.0;
    settings.today_unpaid_secs = 999.0;
    answer(&mut settings, Some(Pay::X1), at(11, 19, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(11, 20, 0));
    near(settings.today_extra, H);
    near(settings.today_unpaid_secs, 0.0);
    assert_eq!(settings.today_date, Some(at(11, 20, 0).date));
    settings.overtime = Some(Overtime {
        date: at(12, 19, 0).date,
        start: f64::from(hm(19, 0)),
        pay: Pay::X3,
    });
    assert!(stop_overtime(&mut settings, &Holidays::default(), at(11, 21, 0)));
    near(settings.today_extra, H);
    assert!(settings.overtime.is_none());
}

#[test]
fn ordinary_schedule_pay_answers_and_invalid_action_times_do_not_mutate_settings() {
    let mut settings = settings();
    let original = settings.clone();
    for now in [at(11, 9, 0), at(11, 11, 0), at(11, 12, 30)] {
        assert!(!answer(&mut settings, Some(Pay::X2), now, true));
        assert_eq!(settings, original);
    }
    assert!(!off_now(&mut settings, &Holidays::default(), at(11, 10, 0)));
    assert!(!off_now(&mut settings, &Holidays::default(), at(11, 19, 0)));
    for now in [
        DateTime {
            secs: f64::NAN,
            ..at(11, 20, 0)
        },
        DateTime {
            secs: -1.0,
            ..at(11, 20, 0)
        },
        DateTime {
            date: Date::new(2026, 2, 30),
            ..at(11, 20, 0)
        },
    ] {
        assert!(!answer(&mut settings, Some(Pay::X2), now, true));
        assert!(!rest_today(&mut settings, &Holidays::default(), now));
        assert!(!off_now(&mut settings, &Holidays::default(), now));
        assert!(!undo_last(&mut settings, &Holidays::default(), now));
        assert!(!stop_overtime(&mut settings, &Holidays::default(), now));
        assert_eq!(settings, original);
    }
}

#[test]
fn wish_savings_exclude_unpaid_segments_and_include_rest_day_schedule_only_after_creation() {
    let mut settings = settings();
    settings.goal_name = "Wish".into();
    settings.goal_amount = 10000.0;
    settings.goal_started_at = Some(at(14, 14, 0));
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    near(snapshot(&settings, at(14, 19, 0)).goal_saved, 5.0 * H * 2.0);
    answer(&mut settings, Some(Pay::Unpaid), at(14, 19, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(14, 21, 0));
    near(settings.goal_saved, 0.0);
    near(snapshot(&settings, at(14, 21, 0)).goal_saved, 5.0 * H * 2.0);
}

#[test]
fn wish_from_a_previous_date_counts_the_full_segment_and_midnight_clips_its_savings() {
    let mut settings = settings();
    settings.goal_name = "Wish".into();
    settings.goal_amount = 10000.0;
    settings.goal_started_at = Some(at(10, 20, 0));
    answer(&mut settings, Some(Pay::X1_5), at(11, 23, 0), false);
    stop_overtime(&mut settings, &Holidays::default(), at(12, 2, 0));
    near(settings.goal_saved, 1.5 * H);
    settings.goal_saved = 0.0;
    settings.goal_started_at = Some(at(12, 23, 30));
    answer(&mut settings, Some(Pay::X2), at(12, 23, 0), false);
    assert!(stop_overtime(&mut settings, &Holidays::default(), at(13, 2, 0)));
    near(settings.goal_saved, H);
}

#[test]
fn case_2_settlement_credits_one_attended_day_and_only_overtime_as_extra() {
    let mut settings = opened(at(11, 10, 0));
    answer(&mut settings, Some(Pay::X1_5), at(11, 19, 0), true);
    answer(&mut settings, None, at(11, 21, 0), true);
    assert!(settle(&mut settings, &Holidays::default(), at(12, 10, 0)));
    assert_eq!(settings.attended_days, 1);
    near(settings.month_extra, 3.0 * H);
    near(snapshot(&settings, at(12, 10, 0)).month_total, D + 3.0 * H);
    near(settings.today_extra, 0.0);
    assert_eq!(settings.answered_off, None);
    assert_eq!(settings.overtime_day, None);
    assert!(!settle(&mut settings, &Holidays::default(), at(12, 11, 0)));
    near(settings.month_extra, 3.0 * H);
}

#[test]
fn case_6_settlement_credits_the_full_rest_day_even_after_an_early_exit() {
    let mut settings = opened(at(14, 10, 0));
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    assert!(settle(&mut settings, &Holidays::default(), at(15, 10, 0)));
    assert_eq!(settings.attended_days, 0);
    near(settings.month_extra, 2.0 * D);
    near(snapshot(&settings, at(15, 10, 0)).month_total, 2.0 * D);
    assert!(settings.day_changes.is_empty());
}

#[test]
fn case_9_settlement_moves_the_early_finish_into_extra_instead_of_attendance() {
    let mut settings = opened(at(11, 10, 0));
    off_now(&mut settings, &Holidays::default(), at(11, 15, 0));
    settle(&mut settings, &Holidays::default(), at(12, 10, 0));
    assert_eq!(settings.attended_days, 0);
    near(settings.month_extra, 3.0 * H);
    assert!(settings.day_changes.is_empty());
}

#[test]
fn case_23_settlement_counts_a_full_unpaid_schedule_and_completed_unpaid_segments() {
    let mut settings = opened(at(14, 10, 0));
    answer(&mut settings, Some(Pay::Unpaid), at(14, 10, 0), false);
    answer(&mut settings, Some(Pay::Unpaid), at(14, 19, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(14, 21, 0));
    settle(&mut settings, &Holidays::default(), at(15, 10, 0));
    near(settings.month_unpaid_secs, 9.0 * 3600.0);
    near(settings.month_extra, 0.0);
    assert_eq!(settings.attended_days, 0);
    near(snapshot(&settings, at(15, 10, 0)).month_unpaid_secs, 9.0 * 3600.0);
}

#[test]
fn case_1_prompt_at_end_jumps_once_even_when_ignored() {
    let settings = settings();
    assert_eq!(card(&settings, at(11, 18, 59), visible()), Prompt::None);
    assert_eq!(card(&settings, at(11, 19, 0), visible()), Prompt::StillWorking);
    let ctx = PromptContext {
        asked_today: true,
        ..visible()
    };
    assert_eq!(card(&settings, at(11, 20, 0), ctx), Prompt::None);
}

#[test]
fn case_5_prompt_on_rest_day_is_followed_by_a_separate_prompt_at_schedule_end() {
    let mut settings = settings();
    assert_eq!(card(&settings, at(14, 10, 0), visible()), Prompt::StillWorking);
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    assert_eq!(card(&settings, at(14, 15, 0), visible()), Prompt::None);
    // The caller resets asked_today after accepting schedule work (R20).
    assert_eq!(card(&settings, at(14, 19, 0), visible()), Prompt::StillWorking);
}

#[test]
fn case_8_off_answer_on_a_rest_day_suppresses_further_prompts() {
    let mut settings = settings();
    assert_eq!(card(&settings, at(14, 10, 0), visible()), Prompt::StillWorking);
    answer(&mut settings, None, at(14, 10, 0), false);
    assert_eq!(card(&settings, at(14, 20, 0), visible()), Prompt::None);
}

#[test]
fn case_9_early_finish_suppresses_the_end_prompt() {
    let mut settings = settings();
    off_now(&mut settings, &Holidays::default(), at(11, 15, 0));
    assert_eq!(card(&settings, at(11, 19, 0), visible()), Prompt::None);
}

#[test]
fn case_10_rest_today_suppresses_prompts_and_adds_nothing_at_settlement() {
    let mut settings = opened(at(11, 9, 0));
    rest_today(&mut settings, &Holidays::default(), at(11, 9, 0));
    assert_eq!(card(&settings, at(11, 19, 0), visible()), Prompt::None);
    settle(&mut settings, &Holidays::default(), at(12, 10, 0));
    near(settings.month_extra, 0.0);
    assert_eq!(settings.attended_days, 0);
    assert!(settings.pending_dates.is_empty());
}

#[test]
fn case_17_next_day_uses_its_own_schedule_for_prompts() {
    let mut settings = opened(at(13, 10, 0));
    answer(&mut settings, Some(Pay::X1_5), at(13, 23, 0), false);
    settle(&mut settings, &Holidays::default(), at(14, 8, 0));
    assert_eq!(card(&settings, at(14, 8, 0), visible()), Prompt::StillWorking);
    let mut settings = opened(at(15, 10, 0));
    answer(&mut settings, Some(Pay::X2), at(15, 23, 0), false);
    settle(&mut settings, &Holidays::default(), at(16, 8, 0));
    assert_eq!(card(&settings, at(16, 8, 0), visible()), Prompt::None);
}

#[test]
fn case_20c_changing_a_rest_day_off_answer_allows_the_end_prompt() {
    let mut settings = settings();
    answer(&mut settings, None, at(14, 10, 0), false);
    answer(&mut settings, Some(Pay::X2), at(14, 14, 0), false);
    assert_eq!(card(&settings, at(14, 19, 0), visible()), Prompt::StillWorking);
}

#[test]
fn case_24_rest_day_early_finish_suppresses_prompts_and_settles_only_three_double_hours() {
    let mut settings = opened(at(14, 10, 0));
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    off_now(&mut settings, &Holidays::default(), at(14, 15, 0));
    assert_eq!(card(&settings, at(14, 19, 0), visible()), Prompt::None);
    settle(&mut settings, &Holidays::default(), at(15, 10, 0));
    near(settings.month_extra, 3.0 * H * 2.0);
    assert_eq!(settings.attended_days, 0);
}

#[test]
fn case_11_an_unopened_scheduled_day_is_queued_and_can_be_answered_absent() {
    let mut settings = opened(at(12, 10, 0));
    settle(&mut settings, &Holidays::default(), at(16, 10, 0));
    assert_eq!(settings.pending_dates, [at(13, 10, 0).date]);
    assert!(answer_attendance(&mut settings, &Holidays::default(), 0, at(16, 10, 0)).is_ok());
    assert!(settings.pending_dates.is_empty());
    assert_eq!(settings.attended_days, 1);
    near(settings.month_extra, 0.0);
}

#[test]
fn case_12_make_up_is_asked_first_and_only_declining_needs_a_record() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    for works in [false, true] {
        let mut settings = settings();
        assert_eq!(prompt(&settings, &holidays, at(13, 19, 0), visible()), Prompt::MakeUp);
        assert_eq!(answer_make_up(&mut settings, &holidays, works, at(13, 19, 0)), !works);
        assert_eq!(
            prompt(
                &settings,
                &holidays,
                at(13, 19, 0),
                PromptContext {
                    make_up_asked: true,
                    ..visible()
                }
            ),
            Prompt::StillWorking
        );
        assert_eq!(compute_with(&settings, &holidays, at(14, 10, 0)).is_workday, works);
        if !works {
            assert_eq!(settings.day_changes[&at(14, 10, 0).date].kind, DayChangeKind::NoMakeUp);
            assert!(!answer_make_up(&mut settings, &holidays, false, at(13, 19, 0)));
        } else {
            assert!(settings.day_changes.is_empty());
        }
    }
}

#[test]
fn case_28_small_week_saturday_is_a_rest_day_prompt() {
    let settings = Settings {
        alternate_weeks: true,
        big_week_anchor: at(2, 10, 0).date,
        ..settings()
    };
    assert!(!snapshot(&settings, at(14, 10, 0)).is_workday);
    assert_eq!(card(&settings, at(14, 10, 0), visible()), Prompt::StillWorking);
}

#[test]
fn case_29_holiday_overrides_big_week_saturday_for_the_prompt() {
    let settings = Settings {
        alternate_weeks: true,
        big_week_anchor: at(9, 10, 0).date,
        ..settings()
    };
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, Some("Holiday".into()));
    assert!(snapshot(&settings, at(14, 10, 0)).is_workday);
    assert!(!compute_with(&settings, &holidays, at(14, 10, 0)).is_workday);
    assert_eq!(
        prompt(&settings, &holidays, at(14, 10, 0), visible()),
        Prompt::StillWorking
    );
}

#[test]
fn case_30_make_up_question_is_skipped_when_weekly_or_big_week_schedule_already_works() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    for alternate in [false, true] {
        let mut settings = settings();
        settings.work_days[6] = !alternate;
        settings.alternate_weeks = alternate;
        settings.big_week_anchor = at(9, 10, 0).date;
        assert_eq!(
            prompt(&settings, &holidays, at(13, 19, 0), visible()),
            Prompt::StillWorking
        );
    }
}

#[test]
fn case_31_unopened_make_up_day_remains_scheduled_and_is_queued() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    let mut settings = opened(at(12, 10, 0));
    assert_eq!(
        prompt(&settings, &holidays, at(13, 19, 0), PromptContext::default()),
        Prompt::None
    );
    assert!(compute_with(&settings, &holidays, at(14, 10, 0)).is_workday);
    assert!(settle(&mut settings, &holidays, at(15, 10, 0)));
    assert_eq!(settings.pending_dates, [at(13, 10, 0).date, at(14, 10, 0).date]);
}

#[test]
fn case_32_declined_make_up_day_can_be_worked_at_a_tier_or_undone_to_ordinary() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    let mut settings = opened(at(13, 10, 0));
    assert!(answer_make_up(&mut settings, &holidays, false, at(13, 19, 0)));
    let mut missed = settings.clone();
    settle(&mut missed, &holidays, at(15, 10, 0));
    assert!(missed.pending_dates.is_empty());
    settle(&mut settings, &holidays, at(14, 10, 0));
    assert_eq!(settings.day_changes[&at(14, 10, 0).date].kind, DayChangeKind::NoMakeUp);
    assert_eq!(
        prompt(&settings, &holidays, at(14, 10, 0), visible()),
        Prompt::StillWorking
    );
    assert!(answer_still_working(
        &mut settings,
        &holidays,
        Some(Pay::X2),
        at(14, 10, 0),
        false
    ));
    near(
        compute_with(&settings, &holidays, at(14, 15, 0)).earned_today,
        3.0 * H * 2.0,
    );
    assert_eq!(
        settings.day_changes[&at(14, 10, 0).date].kind,
        DayChangeKind::Work(Pay::X2)
    );
    assert!(undo_last(&mut settings, &holidays, at(14, 15, 0)));
    assert!(settings.day_changes.is_empty());
    assert!(compute_with(&settings, &holidays, at(14, 15, 0)).is_workday);
    near(compute_with(&settings, &holidays, at(14, 15, 0)).earned_today, 3.0 * H);
}

#[test]
fn case_33_unopened_holidays_are_not_queued_or_paid() {
    let mut holidays = Holidays::default();
    holidays.set(at(11, 10, 0).date, Some("Holiday".into()));
    let mut settings = opened(at(10, 10, 0));
    settle(&mut settings, &holidays, at(12, 10, 0));
    assert!(settings.pending_dates.is_empty());
    assert_eq!(settings.attended_days, 1);
    near(settings.month_extra, 0.0);
}

#[test]
fn case_36_month_end_overtime_goes_to_wish_savings_but_not_the_new_month() {
    for pay in [Pay::X1_5, Pay::Unpaid] {
        let mut settings = opened(at(30, 10, 0));
        settings.month_extra = 999.0;
        settings.month_unpaid_secs = 999.0;
        settings.goal_name = "Wish".into();
        settings.goal_amount = 10000.0;
        settings.goal_started_at = Some(at(30, 23, 30));
        answer(&mut settings, Some(pay), at(30, 23, 0), false);
        near(
            snapshot(
                &settings,
                DateTime {
                    secs: 86400.0,
                    ..at(30, 23, 0)
                },
            )
            .month_total,
            999.0 + D + H * pay.multiplier(),
        );
        let next = DateTime::new(2026, 12, 1, 8, 0, 0.0);
        assert!(settle(&mut settings, &Holidays::default(), next));
        near(settings.month_extra, 0.0);
        near(settings.month_unpaid_secs, 0.0);
        near(settings.goal_saved, 0.5 * H * pay.multiplier());
        near(snapshot(&settings, next).month_total, 0.0);
        near(snapshot(&settings, next).goal_saved, 0.5 * H * pay.multiplier());
        assert_eq!(settings.attended_days, 0);
        assert!(settings.overtime.is_none());
    }
}

#[test]
fn case_37_calendar_changes_preserve_recorded_values_and_pending_answers_still_pay_once() {
    let mut settings = opened(at(11, 10, 0));
    settings.attended_days = 5;
    settings.month_extra = 123.45;
    settings.month_unpaid_secs = 678.0;
    settings.goal_name = "Wish".into();
    settings.goal_amount = 10000.0;
    settings.goal_started_at = Some(at(1, 10, 0));
    settings.goal_saved = 50.0;
    settings.pending_dates = vec![at(6, 10, 0).date, at(9, 10, 0).date];
    let mut holidays = Holidays::default();
    for day in [6, 9] {
        holidays.set(at(day, 10, 0).date, Some("Changed calendar".into()));
    }
    let original = settings.clone();
    assert!(!settle(&mut settings, &holidays, at(11, 10, 0)));
    assert_eq!(settings, original);
    assert!(answer_attendance(&mut settings, &holidays, 1, at(11, 10, 0)).is_ok());
    assert_eq!(settings.attended_days, 6);
    near(settings.goal_saved, 50.0 + D);
    near(settings.month_extra, 123.45);
    near(settings.month_unpaid_secs, 678.0);
    assert!(settings.pending_dates.is_empty());
}

#[test]
fn case_38_salary_changes_reprice_ordinary_attendance_but_leave_recorded_extra_alone() {
    let mut settings = opened(at(11, 10, 0));
    settings.attended_days = 2;
    settings.month_extra = 500.0;
    settings.monthly_salary *= 2.0;
    settle(&mut settings, &Holidays::default(), at(12, 10, 0));
    near(settings.month_extra, 500.0);
    near(snapshot(&settings, at(12, 10, 0)).month_total, 3.0 * D * 2.0 + 500.0);
}

#[test]
fn case_40_backwards_date_does_not_settle_and_voids_the_open_segment() {
    let mut settings = opened(at(12, 10, 0));
    answer(&mut settings, Some(Pay::X1_5), at(12, 19, 0), true);
    let mut expected = settings.clone();
    expected.overtime = None;
    assert!(!settle(&mut settings, &Holidays::default(), at(11, 22, 0)));
    assert_eq!(settings, expected);
    assert!(!settle(&mut settings, &Holidays::default(), at(11, 22, 0)));
}

#[test]
fn live_midnight_crossing_closes_paid_or_unpaid_overtime_and_banks_wish_only_once() {
    for pay in [Pay::X1_5, Pay::Unpaid] {
        let mut settings = opened(at(11, 10, 0));
        settings.goal_name = "Wish".into();
        settings.goal_amount = 10000.0;
        settings.goal_started_at = Some(at(11, 10, 0));
        answer(&mut settings, Some(pay), at(11, 19, 0), true);
        assert!(settle(&mut settings, &Holidays::default(), at(12, 8, 0)));
        near(settings.month_extra, 5.0 * H * pay.multiplier());
        near(
            settings.month_unpaid_secs,
            if pay == Pay::Unpaid { 5.0 * 3600.0 } else { 0.0 },
        );
        near(settings.goal_saved, D + 5.0 * H * pay.multiplier());
        near(
            snapshot(&settings, at(12, 8, 0)).goal_saved,
            D + 5.0 * H * pay.multiplier(),
        );
        assert_eq!(settings.attended_days, 1);
        assert_eq!(settings.today_date, None);
        near(settings.today_extra, 0.0);
        near(settings.today_unpaid_secs, 0.0);
        assert!(settings.overtime.is_none());
        assert!(!settle(&mut settings, &Holidays::default(), at(12, 9, 0)));
    }
}

#[test]
fn startup_discard_then_settlement_credits_only_the_schedule() {
    let mut settings = opened(at(11, 10, 0));
    answer(&mut settings, Some(Pay::X3), at(11, 19, 0), true);
    assert!(discard_overtime(&mut settings));
    settle(&mut settings, &Holidays::default(), at(12, 8, 0));
    near(settings.month_extra, 0.0);
    assert_eq!(settings.attended_days, 1);
}

#[test]
fn settlement_prunes_only_past_changes_and_retains_current_and_tomorrow_entries() {
    let mut settings = opened(at(11, 10, 0));
    for (day, kind) in [
        (10, DayChangeKind::Rest),
        (12, DayChangeKind::Work(Pay::X2)),
        (13, DayChangeKind::NoMakeUp),
    ] {
        settings
            .day_changes
            .insert(at(day, 10, 0).date, DayChange { kind, off_at: None });
    }
    settings.answered_off = Some(at(11, 20, 0).date);
    settings.overtime_day = Some(at(11, 20, 0).date);
    settings.today_date = Some(at(11, 20, 0).date);
    settings.today_extra = 123.0;
    settle(&mut settings, &Holidays::default(), at(12, 8, 0));
    assert_eq!(settings.day_changes.len(), 2);
    assert!(settings.day_changes.contains_key(&at(12, 8, 0).date));
    assert!(settings.day_changes.contains_key(&at(13, 8, 0).date));
    assert_eq!(settings.answered_off, None);
    assert_eq!(settings.overtime_day, None);
    assert_eq!(settings.today_date, None);
    near(settings.month_extra, 123.0);
    assert!(settle(&mut settings, &Holidays::default(), at(14, 8, 0)));
    assert!(settings.pending_dates.is_empty());
    near(settings.month_extra, 123.0 + 2.0 * D);
    assert!(settings.day_changes.is_empty());
}

#[test]
fn prompt_suppression_takes_priority_over_unlock_and_make_up_context() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    let ctx = PromptContext {
        unlocked_after_stop: true,
        ..visible()
    };
    let mut settings = settings();
    assert_eq!(
        prompt(
            &settings,
            &holidays,
            at(13, 19, 0),
            PromptContext {
                window_visible: false,
                ..ctx
            }
        ),
        Prompt::None
    );
    for now in [at(13, 9, 0), at(13, 11, 0), at(13, 12, 30)] {
        assert_eq!(prompt(&settings, &holidays, now, ctx), Prompt::None);
    }
    settings.answered_off = Some(at(13, 19, 0).date);
    assert_eq!(prompt(&settings, &holidays, at(13, 19, 0), ctx), Prompt::None);
    settings.answered_off = None;
    for change in [
        DayChange {
            kind: DayChangeKind::Rest,
            off_at: None,
        },
        DayChange {
            kind: DayChangeKind::OffNow,
            off_at: Some(hm(15, 0)),
        },
        DayChange {
            kind: DayChangeKind::Work(Pay::X2),
            off_at: Some(hm(15, 0)),
        },
    ] {
        settings.day_changes.insert(at(13, 19, 0).date, change);
        assert_eq!(prompt(&settings, &holidays, at(13, 19, 0), ctx), Prompt::None);
    }
    settings.day_changes.clear();
    answer_still_working(&mut settings, &holidays, Some(Pay::X1), at(13, 19, 0), true);
    assert_eq!(prompt(&settings, &holidays, at(13, 19, 0), ctx), Prompt::None);
}

#[test]
fn first_show_after_end_skips_make_up_and_unlock_can_repeat_the_still_working_prompt() {
    let mut holidays = Holidays::default();
    holidays.set(at(14, 10, 0).date, None);
    let mut settings = settings();
    for ctx in [
        PromptContext {
            open_since_before_end: false,
            ..visible()
        },
        PromptContext {
            visible_at_end: false,
            ..visible()
        },
    ] {
        assert_eq!(prompt(&settings, &holidays, at(13, 20, 0), ctx), Prompt::StillWorking);
    }
    let asked = PromptContext {
        asked_today: true,
        make_up_asked: true,
        ..visible()
    };
    assert_eq!(prompt(&settings, &holidays, at(13, 20, 0), asked), Prompt::None);
    answer_still_working(&mut settings, &holidays, Some(Pay::X1), at(13, 19, 0), true);
    stop_overtime(&mut settings, &holidays, at(13, 20, 0));
    assert_eq!(
        prompt(
            &settings,
            &holidays,
            at(13, 20, 30),
            PromptContext {
                unlocked_after_stop: true,
                ..asked
            }
        ),
        Prompt::StillWorking
    );
    settings.day_changes.insert(
        at(14, 10, 0).date,
        DayChange {
            kind: DayChangeKind::Rest,
            off_at: None,
        },
    );
    assert_eq!(
        prompt(&settings, &holidays, at(13, 20, 30), visible()),
        Prompt::StillWorking
    );
}

#[test]
fn case_41_invalid_schedule_suppresses_prompts_without_losing_recorded_segments_at_settlement() {
    let mut settings = opened(at(11, 10, 0));
    settings.today_date = Some(at(11, 20, 0).date);
    settings.today_extra = 123.0;
    settings.today_unpaid_secs = 456.0;
    settings.work_end = settings.work_start;
    assert_eq!(card(&settings, at(11, 20, 0), visible()), Prompt::None);
    assert_eq!(card(&settings, at(14, 10, 0), visible()), Prompt::None);
    settle(&mut settings, &Holidays::default(), at(12, 8, 0));
    near(settings.month_extra, 123.0);
    near(settings.month_unpaid_secs, 456.0);
}

#[test]
fn make_up_answer_ignores_non_make_up_days_and_invalid_instants() {
    let mut settings = settings();
    let original = settings.clone();
    assert!(!answer_make_up(
        &mut settings,
        &Holidays::default(),
        false,
        at(13, 19, 0)
    ));
    let mut holidays = Holidays::default();
    holidays.set(at(12, 10, 0).date, None);
    assert!(!answer_make_up(&mut settings, &holidays, false, at(11, 19, 0)));
    assert!(!answer_make_up(
        &mut settings,
        &holidays,
        false,
        DateTime {
            secs: f64::NAN,
            ..at(11, 19, 0)
        }
    ));
    assert_eq!(settings, original);
}

#[test]
fn case_24a_first_undo_resumes_the_paid_schedule_and_second_undo_restores_the_rest_day() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    off_now(&mut settings, &Holidays::default(), at(14, 15, 0));
    near(snapshot(&settings, at(14, 16, 0)).earned_today, 3.0 * H * 2.0);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 16, 0)));
    assert_eq!(
        settings.day_changes[&at(14, 16, 0).date],
        DayChange {
            kind: DayChangeKind::Work(Pay::X2),
            off_at: None
        }
    );
    let s = snapshot(&settings, at(14, 16, 0));
    assert_eq!(s.state, WorkState::Working);
    near(s.countdown_secs, 3.0 * 3600.0);
    near(s.earned_today, 4.0 * H * 2.0);
    near(s.rate_per_second, H * 2.0 / 3600.0);
    near(snapshot(&settings, at(14, 17, 0)).earned_today, 5.0 * H * 2.0);
    near(snapshot(&settings, at(14, 19, 0)).earned_today, D * 2.0);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 17, 0)));
    assert!(settings.day_changes.is_empty());
    assert_eq!(snapshot(&settings, at(14, 17, 0)).state, WorkState::DayOff);
    near(snapshot(&settings, at(14, 17, 0)).earned_today, 0.0);
    assert!(!undo_last(&mut settings, &Holidays::default(), at(14, 17, 0)));
}

#[test]
fn ordinary_off_now_requires_only_one_undo_then_there_is_nothing_left() {
    let mut settings = settings();
    assert!(!undo_last(&mut settings, &Holidays::default(), at(11, 14, 0)));
    off_now(&mut settings, &Holidays::default(), at(11, 15, 0));
    assert!(undo_last(&mut settings, &Holidays::default(), at(11, 16, 0)));
    assert!(settings.day_changes.is_empty());
    let s = snapshot(&settings, at(11, 16, 0));
    assert_eq!(s.state, WorkState::Working);
    near(s.countdown_secs, 3.0 * 3600.0);
    near(s.earned_today, 4.0 * H);
    near(snapshot(&settings, at(11, 19, 0)).earned_today, D);
    assert!(!undo_last(&mut settings, &Holidays::default(), at(11, 16, 0)));
}

#[test]
fn undo_early_finish_closes_running_overtime_and_both_steps_preserve_completed_ledgers() {
    let mut settings = settings();
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    off_now(&mut settings, &Holidays::default(), at(14, 15, 0));
    answer(&mut settings, Some(Pay::X1_5), at(14, 17, 0), true);
    stop_overtime(&mut settings, &Holidays::default(), at(14, 17, 30));
    answer(&mut settings, Some(Pay::Unpaid), at(14, 17, 45), true);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 18, 0)));
    assert!(settings.overtime.is_none());
    assert_eq!(
        settings.day_changes[&at(14, 18, 0).date].kind,
        DayChangeKind::Work(Pay::X2)
    );
    assert_eq!(settings.day_changes[&at(14, 18, 0).date].off_at, None);
    near(
        snapshot(&settings, at(14, 18, 0)).earned_today,
        6.0 * H * 2.0 + H * 0.75,
    );
    near(settings.today_extra, H * 0.75);
    near(settings.today_unpaid_secs, 900.0);
    assert!(undo_last(&mut settings, &Holidays::default(), at(14, 18, 0)));
    let s = snapshot(&settings, at(14, 18, 0));
    near(s.earned_today, H * 0.75);
    near(s.unpaid_secs_today, 900.0);
    assert!(!undo_last(&mut settings, &Holidays::default(), at(14, 18, 0)));
}

#[test]
fn change_pay_reprices_the_whole_rest_day_and_preserves_an_early_finish() {
    let mut settings = settings();
    settings.last_overtime_pay = Some(Pay::X3);
    answer(&mut settings, Some(Pay::X2), at(14, 10, 0), false);
    let mut via_answer = settings.clone();
    assert!(change_pay(
        &mut settings,
        &Holidays::default(),
        Pay::Unpaid,
        at(14, 15, 0)
    ));
    assert!(answer(&mut via_answer, Some(Pay::Unpaid), at(14, 15, 0), false));
    assert_eq!(settings, via_answer);
    let s = snapshot(&settings, at(14, 15, 0));
    near(s.earned_today, 0.0);
    near(s.unpaid_secs_today, 3.0 * 3600.0);
    assert!(s.unpaid);
    assert!(change_pay(
        &mut settings,
        &Holidays::default(),
        Pay::X1_5,
        at(14, 16, 0)
    ));
    let s = snapshot(&settings, at(14, 16, 0));
    near(s.earned_today, 4.0 * H * 1.5);
    near(s.unpaid_secs_today, 0.0);
    off_now(&mut settings, &Holidays::default(), at(14, 16, 0));
    assert!(change_pay(&mut settings, &Holidays::default(), Pay::X3, at(14, 17, 0)));
    near(snapshot(&settings, at(14, 17, 0)).earned_today, 4.0 * H * 3.0);
    assert_eq!(settings.day_changes[&at(14, 17, 0).date].off_at, Some(hm(16, 0)));
    assert_eq!(settings.last_rest_day_pay, Some(Pay::X3));
    assert_eq!(settings.last_overtime_pay, Some(Pay::X3));
    assert!(!change_pay(&mut settings, &Holidays::default(), Pay::X3, at(14, 17, 0)));
}

#[test]
fn change_pay_reprices_the_whole_segment_and_updates_only_its_original_memory() {
    for day in [11, 14] {
        let mut settings = settings();
        settings.last_rest_day_pay = Some(Pay::X3);
        settings.last_overtime_pay = Some(Pay::X1_25);
        settings.today_date = Some(at(day, 20, 0).date);
        settings.today_extra = 42.0;
        settings.today_unpaid_secs = 123.0;
        settings.goal_name = "Wish".into();
        settings.goal_amount = 10000.0;
        settings.goal_started_at = Some(at(day, 20, 30));
        settings.goal_saved = 17.0;
        answer(&mut settings, Some(Pay::X1_5), at(day, 20, 0), false);
        for (pay, now) in [(Pay::Unpaid, at(day, 21, 0)), (Pay::X2, at(day, 21, 30))] {
            let mut via_answer = settings.clone();
            assert!(change_pay(&mut settings, &Holidays::default(), pay, now));
            assert!(answer(&mut via_answer, Some(pay), now, true));
            assert_eq!(settings, via_answer);
            assert_eq!(
                settings.overtime,
                Some(Overtime {
                    date: now.date,
                    start: f64::from(hm(20, 0)),
                    pay
                })
            );
            near(settings.today_extra, 42.0);
            near(settings.today_unpaid_secs, 123.0);
            near(settings.goal_saved, 17.0);
            let s = snapshot(&settings, now);
            let daily = if day == 11 { D } else { 0.0 };
            if pay == Pay::Unpaid {
                near(s.earned_today, daily + 42.0);
                near(s.unpaid_secs_today, 3600.0 + 123.0);
                near(s.goal_saved, 17.0);
                assert!(s.unpaid);
            } else {
                near(s.earned_today, daily + 42.0 + 1.5 * H * 2.0);
                near(s.unpaid_secs_today, 123.0);
                near(s.goal_saved, 17.0 + H * 2.0);
                assert!(!s.unpaid);
            }
            assert_eq!(
                settings.last_overtime_pay,
                Some(if day == 11 { pay } else { Pay::X1_25 })
            );
            assert_eq!(settings.last_rest_day_pay, Some(if day == 14 { pay } else { Pay::X3 }));
        }
        assert!(!change_pay(
            &mut settings,
            &Holidays::default(),
            Pay::X2,
            at(day, 22, 0)
        ));
        stop_overtime(&mut settings, &Holidays::default(), at(day, 22, 0));
        near(settings.today_extra, 42.0 + H * 4.0);
        near(settings.today_unpaid_secs, 123.0);
        near(settings.goal_saved, 17.0 + H * 3.0);
    }
}

#[test]
fn change_pay_without_a_work_change_or_today_segment_and_invalid_times_are_no_ops() {
    let mut settings = settings();
    for kind in [
        None,
        Some(DayChangeKind::Rest),
        Some(DayChangeKind::NoMakeUp),
        Some(DayChangeKind::OffNow),
    ] {
        settings.day_changes.clear();
        if let Some(kind) = kind {
            settings.day_changes.insert(
                at(11, 15, 0).date,
                DayChange {
                    kind,
                    off_at: Some(hm(14, 0)),
                },
            );
        }
        let original = settings.clone();
        assert!(!change_pay(&mut settings, &Holidays::default(), Pay::X2, at(11, 15, 0)));
        assert_eq!(settings, original);
    }
    settings.day_changes.clear();
    settings.overtime = Some(Overtime {
        date: at(10, 19, 0).date,
        start: f64::from(hm(19, 0)),
        pay: Pay::X1,
    });
    let original = settings.clone();
    assert!(!change_pay(&mut settings, &Holidays::default(), Pay::X2, at(11, 20, 0)));
    assert_eq!(settings, original);
    settings.day_changes.insert(
        at(11, 15, 0).date,
        DayChange {
            kind: DayChangeKind::Work(Pay::X2),
            off_at: None,
        },
    );
    let original = settings.clone();
    for now in [
        DateTime {
            secs: f64::NAN,
            ..at(11, 15, 0)
        },
        DateTime {
            secs: -1.0,
            ..at(11, 15, 0)
        },
    ] {
        assert!(!change_pay(&mut settings, &Holidays::default(), Pay::Unpaid, now));
        assert_eq!(settings, original);
    }
}
