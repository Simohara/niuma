//! Ticket 02: the C# `CoreSalaryEngineTests` translated one for one, plus the new lunch switch.
//! Expected values are the C# ones unchanged.

// Test helpers may unwrap: a failure here is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use niuma::salary::{
    Date, DateTime, Holidays, Settings, Snapshot, WorkState, answer_attendance, change_wish, compute, compute_with, hm,
    settle,
};

/// xUnit's `Assert.Equal(expected, actual, digits)`: equal after rounding to `digits` decimals.
fn approx(actual: f64, expected: f64, digits: i32) {
    let tolerance = 0.5 * 10f64.powi(-digits);
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected} to {digits} digits, got {actual}"
    );
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-6, "expected {expected}, got {actual}");
}

fn nov(day: u8, hour: u32, minute: u32, second: f64) -> DateTime {
    DateTime::new(2026, 11, day, hour, minute, second)
}

fn plus_days(date: Date, days: i64) -> Date {
    Date::from_days(date.to_days() + days)
}

fn assert_zero_financials(s: &Snapshot) {
    assert_eq!(s.daily_full, 0.0);
    assert_eq!(s.hourly_rate, 0.0);
    assert_eq!(s.earned_today, 0.0);
    assert_eq!(s.rate_per_second, 0.0);
    assert_eq!(s.month_total, 0.0);
    assert_eq!(s.goal_remaining_secs, 0.0);
    assert!(s.progress.is_finite());
}

#[test]
fn photo_two_matches_salary_and_countdown() {
    let s = compute(&Settings::default(), nov(3, 13, 44, 36.0));
    assert_eq!(s.state, WorkState::Working);
    assert!(s.is_workday);
    approx(s.hourly_rate, 119.05, 2);
    approx(s.daily_full, 833.33, 2);
    approx(s.rate_per_second, 0.0331, 4);
    assert_eq!(s.total_hours, 7.0);
    approx(s.worked_hours, 1.743333333, 8);
    approx(s.earned_today, 207.54, 2);
    approx(s.progress, 0.249, 3);
    near(s.countdown_secs, (5 * 3600 + 15 * 60 + 24) as f64);
    approx(s.month_total, 1040.87, 2);
    assert_eq!(s.goal_remaining_secs, 0.0);
    assert_eq!(s.goal_amount, 0.0);
    assert!(!s.goal_reached);
}

#[test]
fn photo_one_countdown_matches() {
    let s = compute(&Settings::default(), nov(3, 13, 45, 53.0));
    near(s.countdown_secs, (5 * 3600 + 14 * 60 + 7) as f64);
}

#[test]
fn state_boundaries_exclude_lunch_and_clamp_paid_time() {
    let cases = [
        (9, 30, WorkState::BeforeWork, 0.0, 1.0, false),
        (10, 30, WorkState::Working, 0.0, 8.5, false),
        (12, 0, WorkState::LunchBreak, 1.5, 7.0, false),
        (13, 0, WorkState::LunchBreak, 1.5, 6.0, false),
        (13, 30, WorkState::Working, 1.5, 5.5, false),
        (19, 0, WorkState::AfterWork, 7.0, 0.0, true),
        (23, 59, WorkState::AfterWork, 7.0, 0.0, true),
    ];
    for (hour, minute, state, worked, countdown_hours, full) in cases {
        let s = compute(&Settings::default(), nov(3, hour, minute, 0.0));
        assert_eq!(s.state, state, "{hour}:{minute}");
        assert_eq!(s.worked_hours, worked, "{hour}:{minute}");
        near(s.countdown_secs, countdown_hours * 3600.0);
        approx(s.progress, worked / 7.0, 10);
        let rate = if state == WorkState::Working {
            s.hourly_rate / 3600.0
        } else {
            0.0
        };
        assert_eq!(s.rate_per_second, rate, "{hour}:{minute}");
        if full {
            assert_eq!(s.earned_today, s.daily_full, "{hour}:{minute}");
        }
    }
}

#[test]
fn day_off_keeps_hourly_rate_and_prior_month_earnings() {
    let s = compute(&Settings::default(), nov(8, 14, 0, 0.0));
    assert_eq!(s.state, WorkState::DayOff);
    assert!(!s.is_workday);
    approx(s.hourly_rate, 119.05, 2);
    assert_eq!(s.total_hours, 7.0);
    assert_eq!(s.daily_full, 0.0);
    assert_eq!(s.earned_today, 0.0);
    assert_eq!(s.worked_hours, 0.0);
    assert_eq!(s.progress, 0.0);
    assert_eq!(s.rate_per_second, 0.0);
    assert_eq!(s.countdown_secs, 0.0);
    approx(s.month_total, 4166.67, 2);
    near(s.goal_remaining_secs, 0.0);
}

#[test]
fn big_week_saturdays_work_in_both_directions() {
    // The anchor is a Wednesday; Monday-based parity must ignore its weekday.
    let settings = Settings {
        alternate_weeks: true,
        big_week_anchor: Date::new(2026, 11, 4),
        ..Settings::default()
    };
    let first = Date::new(2026, 11, 7);
    for (offset_days, expected) in [
        (0, true),
        (7, false),
        (14, true),
        (-14, true),
        (-21, false),
        (-28, true),
    ] {
        let saturday = plus_days(first, offset_days);
        assert_eq!(saturday.weekday(), 6);
        let s = compute(
            &settings,
            DateTime {
                date: saturday,
                secs: 14.0 * 3600.0,
            },
        );
        assert_eq!(s.is_workday, expected, "{saturday:?}");
    }
}

#[test]
fn explicit_saturday_is_a_workday_even_in_small_weeks() {
    let mut settings = Settings {
        alternate_weeks: true,
        ..Settings::default()
    };
    settings.work_days[6] = true;
    assert!(compute(&settings, nov(14, 0, 0, 0.0)).is_workday);
}

#[test]
fn month_count_refreshes_after_mutation_and_date_changes() {
    let mut settings = Settings::default();
    let now = nov(9, 9, 0, 0.0);
    approx(compute(&settings, now).month_total, 4166.67, 2);
    settings.alternate_weeks = true;
    approx(compute(&settings, now).month_total, 5000.0, 8);
    settings.big_week_anchor = plus_days(settings.big_week_anchor, 7);
    approx(compute(&settings, now).month_total, 4166.67, 2);
    settings.work_days[0] = true;
    approx(compute(&settings, now).month_total, 5833.33, 2);
    settings.monthly_salary = 40000.0;
    approx(compute(&settings, now).month_total, 11666.67, 2);
    approx(compute(&settings, nov(10, 9, 0, 0.0)).month_total, 13333.33, 2);
    assert_eq!(
        compute(&settings, DateTime::new(2026, 12, 1, 9, 0, 0.0)).month_total,
        0.0
    );
}

#[test]
fn reached_goal_has_zero_remaining_time() {
    for amount in [100.0, 0.0, -100.0] {
        let settings = Settings {
            goal_name: "午饭".to_string(),
            goal_amount: amount,
            goal_started_at: Some(nov(3, 9, 0, 0.0)),
            ..Settings::default()
        };
        let s = compute(&settings, nov(3, 19, 0, 0.0));
        assert!(s.goal_reached, "{amount}");
        assert_eq!(s.goal_remaining_secs, 0.0, "{amount}");
        assert_eq!(s.goal_amount, amount);
    }
}

#[test]
fn invalid_pay_divisors_produce_zero_financial_values() {
    let smallest = f64::from_bits(1); // C# double.Epsilon
    for pay_days in [0.0, -1.0, f64::NAN, f64::INFINITY, smallest] {
        let settings = Settings {
            pay_days_per_month: pay_days,
            ..Settings::default()
        };
        assert_zero_financials(&compute(&settings, nov(3, 14, 0, 0.0)));
    }
}

#[test]
fn invalid_work_intervals_produce_zeros() {
    for (start, end) in [(19, 10), (10, 10), (-1, 19), (10, 25)] {
        let settings = Settings {
            work_start: hm(start, 0),
            work_end: hm(end, 0),
            ..Settings::default()
        };
        let s = compute(&settings, nov(3, 14, 0, 0.0));
        assert_zero_financials(&s);
        assert_eq!(s.total_hours, 0.0, "{start}-{end}");
    }
}

#[test]
fn invalid_lunch_is_ignored() {
    for (start, end) in [(9, 12), (18, 20), (13, 12), (12, 12)] {
        let settings = Settings {
            lunch_start: hm(start, 0),
            lunch_end: hm(end, 0),
            ..Settings::default()
        };
        let s = compute(&settings, nov(3, 14, 0, 0.0));
        assert_eq!(s.total_hours, 8.5, "{start}-{end}");
        assert_eq!(s.worked_hours, 3.5, "{start}-{end}");
        assert_eq!(s.state, WorkState::Working, "{start}-{end}");
    }
}

#[test]
fn fully_unpaid_day_and_extreme_values_never_panic_or_produce_nonfinite_outputs() {
    let now = nov(3, 14, 0, 0.0);
    let defaults = Settings::default();
    let all_lunch = Settings {
        lunch_start: defaults.work_start,
        lunch_end: defaults.work_end,
        ..Settings::default()
    };
    assert_zero_financials(&compute(&all_lunch, now));
    let nan = Settings {
        monthly_salary: f64::NAN,
        goal_amount: f64::NAN,
        ..Settings::default()
    };
    assert_zero_financials(&compute(&nan, now));
    let infinite = Settings {
        monthly_salary: f64::INFINITY,
        ..Settings::default()
    };
    assert_zero_financials(&compute(&infinite, now));

    // C# used WorkDays = null; the closest Rust input is no workdays at all.
    let no_days = Settings {
        work_days: [false; 7],
        alternate_weeks: true,
        big_week_anchor: Date::new(1, 1, 1),
        ..Settings::default()
    };
    assert_eq!(
        compute(&no_days, DateTime::new(1, 1, 1, 0, 0, 0.0)).state,
        WorkState::DayOff
    );
    assert_eq!(
        compute(&no_days, DateTime::new(9999, 12, 31, 23, 59, 59.9999999)).state,
        WorkState::DayOff
    );

    let tiny = Settings {
        monthly_salary: f64::from_bits(1),
        goal_amount: f64::MAX,
        ..Settings::default()
    };
    assert_eq!(compute(&tiny, now).goal_remaining_secs, 0.0);
}

// ---------- lunch switch (new in the Rust version) ----------

fn lunch_off() -> Settings {
    Settings {
        lunch_enabled: false,
        ..Settings::default()
    }
}

#[test]
fn lunch_off_has_zero_lunch_and_rates_without_it() {
    let s = compute(&lunch_off(), nov(3, 14, 0, 0.0));
    assert_eq!(s.total_hours, 8.5);
    approx(s.daily_full, 833.33, 2);
    near(s.hourly_rate, 20000.0 / 24.0 / 8.5);
    assert_eq!(s.worked_hours, 3.5);
    near(s.earned_today, 3.5 * s.hourly_rate);
    near(s.rate_per_second, s.hourly_rate / 3600.0);
}

#[test]
fn lunch_off_stays_working_through_the_lunch_window() {
    let hourly = 20000.0 / 24.0 / 8.5;
    for (hour, minute, second) in [(12, 0, 0.0), (12, 45, 0.0), (13, 29, 59.0), (13, 30, 0.0)] {
        let now = nov(3, hour, minute, second);
        let s = compute(&lunch_off(), now);
        let worked = (now.secs - hm(10, 30) as f64) / 3600.0;
        assert_eq!(s.state, WorkState::Working, "{hour}:{minute}");
        near(s.worked_hours, worked);
        near(s.earned_today, worked * hourly);
        near(s.progress, worked / 8.5);
        near(s.countdown_secs, hm(19, 0) as f64 - now.secs);
        near(s.rate_per_second, hourly / 3600.0);
        near(s.goal_remaining_secs, 0.0);
    }
}

#[test]
fn lunch_off_end_of_day_pays_full_day() {
    let s = compute(&lunch_off(), nov(3, 19, 0, 0.0));
    assert_eq!(s.state, WorkState::AfterWork);
    assert_eq!(s.worked_hours, 8.5);
    assert_eq!(s.progress, 1.0);
    assert_eq!(s.earned_today, s.daily_full);
}

// ---------- ticket 26: attendance and wish savings ----------

fn savings(at: DateTime) -> Settings {
    let holidays = Holidays::default();
    let mut settings = Settings {
        monthly_salary: 2400.0,
        pay_days_per_month: 24.0,
        work_start: hm(9, 0),
        work_end: hm(17, 0),
        lunch_enabled: false,
        mini_left: 0.0,
        mini_top: 0.0,
        panel_left: 0.0,
        panel_top: 0.0,
        ..Settings::default()
    };
    assert!(settle(&mut settings, &holidays, at));
    let old = settings.clone();
    settings.goal_name = "轻舟".into();
    settings.goal_amount = 10000.0;
    change_wish(&old, &mut settings, &holidays, at);
    settings
}

#[test]
fn wish_creation_counts_only_paid_time_after_creation_and_rolls_it_forward() {
    let holidays = Holidays::default();
    for (hour, minute, expected) in [(8, 0, 100.0), (12, 0, 62.5), (17, 0, 0.0), (23, 0, 0.0)] {
        let mut settings = savings(nov(2, hour, minute, 0.0));
        near(compute(&settings, nov(2, 23, 59, 0.0)).goal_saved, expected);
        assert!(settle(&mut settings, &holidays, nov(3, 8, 0, 0.0)));
        near(settings.goal_saved, expected);
    }
    let mut settings = savings(nov(2, 13, 0, 0.0));
    near(compute(&settings, nov(2, 12, 0, 0.0)).goal_saved, 0.0);
    near(compute(&settings, nov(2, 15, 0, 0.0)).goal_saved, 25.0);
    near(
        compute(&settings, nov(2, 15, 0, 0.0)).goal_remaining_secs,
        798.0 * 3600.0,
    );
    let unchanged = settings.clone();
    assert!(!settle(&mut settings, &holidays, nov(2, 23, 0, 0.0)));
    assert_eq!(settings, unchanged);
    assert!(settle(&mut settings, &holidays, nov(3, 12, 0, 0.0)));
    near(settings.goal_saved, 50.0);
    assert_eq!(settings.attended_days, 1);
    near(compute(&settings, nov(3, 12, 0, 0.0)).goal_saved, 87.5);
}

#[test]
fn three_opened_workdays_credit_partial_first_full_middle_and_live_today() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 13, 0, 0.0));
    // Opening after work still counts the whole day, even after a reload.
    settle(&mut settings, &holidays, nov(3, 23, 59, 0.0));
    let mut reloaded = settings.clone();
    assert!(!settle(&mut reloaded, &holidays, nov(3, 23, 59, 30.0)));
    settle(&mut reloaded, &holidays, nov(4, 11, 0, 0.0));
    let snapshot = compute(&reloaded, nov(4, 11, 0, 0.0));
    near(snapshot.goal_saved, 50.0 + 100.0 + 25.0);
    near(snapshot.month_total, 200.0 + 25.0);
    assert_eq!(snapshot.pending_days, 0);
}

#[test]
fn missed_workdays_wait_for_answer_and_answers_are_idempotent() {
    let holidays = Holidays::default();
    let now = nov(10, 9, 0, 0.0);
    let mut settings = savings(nov(5, 9, 0, 0.0));
    settle(&mut settings, &holidays, now);
    assert_eq!(settings.pending_dates, [Date::new(2026, 11, 6), Date::new(2026, 11, 9)]);
    let before = compute(&settings, now);
    assert_eq!(before.pending_days, 2);
    let mut none = settings.clone();
    assert!(answer_attendance(&mut settings, &holidays, 1, now).unwrap());
    let after = compute(&settings, now);
    near(after.goal_saved, before.goal_saved + 100.0);
    near(after.month_total, before.month_total + 100.0);
    assert_eq!(after.pending_days, 0);
    assert!(!settle(&mut settings, &holidays, now));
    assert!(!answer_attendance(&mut settings, &holidays, 0, now).unwrap());
    assert!(answer_attendance(&mut none, &holidays, 0, now).unwrap());
    near(compute(&none, now).goal_saved, before.goal_saved);
    near(compute(&none, now).month_total, before.month_total);
    assert!(!settle(&mut none, &holidays, now));
}

#[test]
fn missed_days_use_holiday_and_makeup_workday_rules() {
    let mut holidays = Holidays::default();
    holidays.set(Date::new(2026, 11, 6), Some("假日".into()));
    holidays.set(Date::new(2026, 11, 7), None);
    let mut settings = savings(nov(5, 9, 0, 0.0));
    settle(&mut settings, &holidays, nov(9, 9, 0, 0.0));
    assert!(!compute_with(&settings, &holidays, nov(6, 12, 0, 0.0)).is_workday);
    assert!(compute_with(&settings, &holidays, nov(7, 12, 0, 0.0)).is_workday);
    assert_eq!(settings.pending_dates, [Date::new(2026, 11, 7)]);
    let before = compute_with(&settings, &holidays, nov(9, 9, 0, 0.0));
    answer_attendance(&mut settings, &holidays, 1, nov(9, 9, 0, 0.0)).unwrap();
    near(
        compute_with(&settings, &holidays, nov(9, 9, 0, 0.0)).goal_saved,
        before.goal_saved + 100.0,
    );
}

#[test]
fn cross_month_answers_credit_recent_days_only_to_current_month() {
    let holidays = Holidays::default();
    let opened = DateTime::new(2026, 10, 29, 9, 0, 0.0);
    let now = nov(3, 9, 0, 0.0);
    let mut settings = savings(opened);
    settle(&mut settings, &holidays, now);
    assert_eq!(settings.attended_days, 0);
    near(settings.goal_saved, 100.0);
    assert_eq!(
        settings.pending_dates,
        [Date::new(2026, 10, 30), Date::new(2026, 11, 2)]
    );
    let mut all = settings.clone();
    answer_attendance(&mut settings, &holidays, 1, now).unwrap();
    assert_eq!(settings.attended_days, 1);
    near(settings.goal_saved, 200.0);
    answer_attendance(&mut all, &holidays, 2, now).unwrap();
    assert_eq!(all.attended_days, 1);
    near(all.goal_saved, 300.0);
}

#[test]
fn month_rollover_resets_attendance_without_resetting_wish_savings() {
    let holidays = Holidays::default();
    let mut settings = savings(DateTime::new(2026, 10, 30, 13, 0, 0.0));
    settle(&mut settings, &holidays, nov(1, 12, 0, 0.0));
    assert_eq!(settings.attendance_month, Some(Date::new(2026, 11, 1)));
    assert_eq!(settings.attended_days, 0);
    near(settings.goal_saved, 50.0);
    near(compute(&settings, nov(1, 12, 0, 0.0)).month_total, 0.0);
    assert!(settings.pending_dates.is_empty());
}

#[test]
fn migration_initializes_past_workdays_with_holiday_overrides_once() {
    let mut holidays = Holidays::default();
    holidays.set(Date::new(2026, 11, 3), Some("假日".into()));
    holidays.set(Date::new(2026, 11, 7), None);
    let mut settings = niuma::platform::parse_settings(r#"{"GoalName":"旧心愿","GoalAmount":20}"#).unwrap();
    assert!(settings.goal_name.is_empty());
    assert_eq!(settings.goal_amount, 0.0);
    assert!(settle(&mut settings, &holidays, nov(9, 9, 0, 0.0)));
    assert_eq!(settings.attended_days, 5);
    assert_eq!(settings.last_open_date, Some(Date::new(2026, 11, 9)));
    assert!(settings.pending_dates.is_empty());
    holidays.set(Date::new(2026, 11, 4), Some("另一个假日".into()));
    assert!(!settle(&mut settings, &holidays, nov(9, 12, 0, 0.0)));
    assert_eq!(settings.attended_days, 5);
}

#[test]
fn wish_edits_reset_only_for_name_change_and_latch_lowered_target() {
    let holidays = Holidays::default();
    let mut old = savings(nov(2, 13, 0, 0.0));
    let now = nov(3, 11, 0, 0.0);
    settle(&mut old, &holidays, now);
    let before = compute(&old, now).goal_saved;
    near(before, 75.0);
    let mut edited = old.clone();
    edited.goal_amount = 20000.0;
    change_wish(&old, &mut edited, &holidays, now);
    assert_eq!(edited.goal_started_at, old.goal_started_at);
    near(edited.goal_saved, old.goal_saved);
    near(compute(&edited, now).goal_saved, before);

    edited.goal_amount = 60.0;
    change_wish(&old, &mut edited, &holidays, now);
    assert!(compute(&edited, now).goal_reached);
    near(compute(&edited, now).goal_saved, before);
    let completed = edited.clone();
    edited.goal_amount = 10000.0;
    change_wish(&completed, &mut edited, &holidays, now);
    settle(&mut edited, &holidays, nov(4, 12, 0, 0.0));
    near(compute(&edited, nov(4, 12, 0, 0.0)).goal_saved, before);
    assert!(edited.goal_completed);
    assert!(!compute(&edited, nov(4, 12, 0, 0.0)).goal_reached);

    let prior = edited.clone();
    edited.goal_name = "新愿".into();
    change_wish(&prior, &mut edited, &holidays, nov(4, 12, 0, 0.0));
    assert_eq!(edited.goal_started_at, Some(nov(4, 12, 0, 0.0)));
    assert!(!edited.goal_completed);
    near(compute(&edited, nov(4, 12, 0, 0.0)).goal_saved, 0.0);
    let prior = edited.clone();
    edited.goal_name.clear();
    change_wish(&prior, &mut edited, &holidays, now);
    assert_eq!(edited.goal_started_at, None);
    assert_eq!(edited.goal_saved, 0.0);
    assert_eq!(edited.goal_amount, 0.0);
    assert!(!compute(&edited, now).goal_reached);
}

#[test]
fn completed_wish_stays_frozen_after_reopening_on_later_days() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 13, 0, 0.0));
    settings.goal_amount = 60.0;
    settle(&mut settings, &holidays, nov(3, 10, 0, 0.0));
    let reached = compute(&settings, nov(3, 10, 0, 0.0));
    assert!(reached.goal_reached);
    near(reached.goal_saved, 60.0);
    settle(&mut settings, &holidays, nov(5, 12, 0, 0.0));
    near(compute(&settings, nov(5, 12, 0, 0.0)).goal_saved, 60.0);
    assert_eq!(settings.pending_dates, [Date::new(2026, 11, 4)]);
    answer_attendance(&mut settings, &holidays, 1, nov(5, 12, 0, 0.0)).unwrap();
    near(compute(&settings, nov(5, 12, 0, 0.0)).goal_saved, 60.0);
}

#[test]
fn unanswered_gaps_accumulate_without_crediting_opened_days_twice() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 9, 0, 0.0));
    settle(&mut settings, &holidays, nov(4, 9, 0, 0.0));
    settle(&mut settings, &holidays, nov(6, 9, 0, 0.0));
    assert_eq!(settings.pending_dates, [Date::new(2026, 11, 3), Date::new(2026, 11, 5)]);
    let mut renamed = settings.clone();
    renamed.goal_name = "后来".into();
    change_wish(&settings, &mut renamed, &holidays, nov(6, 9, 0, 0.0));
    answer_attendance(&mut renamed, &holidays, 2, nov(6, 9, 0, 0.0)).unwrap();
    near(renamed.goal_saved, 0.0);
    assert_eq!(renamed.attended_days, 4);
}

#[test]
fn no_wish_still_queues_days_and_invalid_answers_do_not_mutate_settings() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 9, 0, 0.0));
    let old = settings.clone();
    settings.goal_name.clear();
    change_wish(&old, &mut settings, &holidays, nov(2, 9, 0, 0.0));
    let original = settings.clone();
    assert!(answer_attendance(&mut settings, &holidays, 10, nov(4, 9, 0, 0.0)).is_err());
    assert_eq!(settings, original);
    settle(&mut settings, &holidays, nov(4, 9, 0, 0.0));
    assert_eq!(compute(&settings, nov(4, 9, 0, 0.0)).pending_days, 1);
    assert!(!settle(&mut settings, &holidays, nov(3, 9, 0, 0.0)));
    assert!(answer_attendance(&mut settings, &holidays, 0, nov(3, 9, 0, 0.0)).is_err());
    let invalid = DateTime {
        secs: f64::NAN,
        ..nov(5, 9, 0, 0.0)
    };
    assert!(!settle(&mut settings, &holidays, invalid));
    assert!(answer_attendance(&mut settings, &holidays, 0, invalid).is_err());
}

#[test]
fn wish_created_during_lunch_excludes_unpaid_time_and_day_off_creation_adds_nothing() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 12, 30, 0.0));
    settings.lunch_enabled = true;
    settings.lunch_start = hm(12, 0);
    settings.lunch_end = hm(13, 0);
    near(compute(&settings, nov(2, 12, 59, 0.0)).goal_saved, 0.0);
    near(compute(&settings, nov(2, 14, 0, 0.0)).goal_saved, 100.0 / 7.0);
    settle(&mut settings, &holidays, nov(3, 8, 0, 0.0));
    near(settings.goal_saved, 400.0 / 7.0);
    let mut weekend = savings(nov(8, 12, 0, 0.0));
    near(compute(&weekend, nov(8, 17, 0, 0.0)).goal_saved, 0.0);
    settle(&mut weekend, &holidays, nov(9, 10, 0, 0.0));
    near(compute(&weekend, nov(9, 10, 0, 0.0)).goal_saved, 12.5);
}

#[test]
fn missing_attendance_month_migrates_even_if_last_open_date_is_present() {
    let holidays = Holidays::default();
    for last in [nov(9, 8, 0, 0.0).date, nov(5, 8, 0, 0.0).date] {
        let mut settings = Settings {
            last_open_date: Some(last),
            ..Settings::default()
        };
        assert!(settle(&mut settings, &holidays, nov(9, 9, 0, 0.0)));
        assert_eq!(settings.attended_days, 5);
        assert!(settings.pending_dates.is_empty());
        assert!(!settle(&mut settings, &holidays, nov(9, 10, 0, 0.0)));
    }
}

#[test]
fn invalid_schedule_does_not_erase_a_frozen_wish_at_settlement() {
    let holidays = Holidays::default();
    let mut settings = savings(nov(2, 9, 0, 0.0));
    settings.goal_saved = 100.0;
    settings.goal_completed = true;
    settings.goal_amount = 200.0;
    settings.work_end = settings.work_start;
    settle(&mut settings, &holidays, nov(3, 9, 0, 0.0));
    near(settings.goal_saved, 100.0);
    assert!(settings.goal_completed);
    assert!(!compute(&settings, nov(3, 12, 0, 0.0)).goal_reached);
}
