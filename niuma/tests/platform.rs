//! Ticket 02: the C# Platform tests (settings store, auto-start, screen placement) translated, plus the
//! legacy settings file and the legacy write-back format. The tray test is not ported.

// Test helpers may unwrap: a failure here is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use niuma::platform::{
    Area, autostart_command, autostart_matches, ensure_on_screen, format_settings, load_settings, parse_settings,
    save_settings,
};
use niuma::salary::{Calendar, Date, DateTime, DayChange, DayChangeKind, Overtime, Pay, Settings, hm};
use std::fs;
use std::path::{Path, PathBuf};

// ---------- helpers ----------

/// A unique, not-yet-created directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("niuma-tests-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        TempDir(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn file_count(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `Settings == Settings` with NaN positions comparing equal.
fn assert_same(actual: &Settings, expected: &Settings) {
    fn key(s: &Settings) -> Settings {
        let fix = |v: f64| if v.is_nan() { f64::INFINITY } else { v };
        Settings {
            mini_left: fix(s.mini_left),
            mini_top: fix(s.mini_top),
            panel_left: fix(s.panel_left),
            panel_top: fix(s.panel_top),
            ..s.clone()
        }
    }
    assert_eq!(key(actual), key(expected));
}

fn assert_nan_positions(s: &Settings) {
    assert!(s.mini_left.is_nan() && s.mini_top.is_nan() && s.panel_left.is_nan() && s.panel_top.is_nan());
}

fn custom_settings() -> Settings {
    let mut s = Settings {
        monthly_salary: 12345.67,
        pay_days_per_month: 21.0,
        work_start: hm(9, 0),
        work_end: hm(18, 30),
        lunch_start: hm(12, 30),
        lunch_end: hm(13, 0),
        lunch_enabled: false,
        alternate_weeks: true,
        big_week_anchor: Date::new(2026, 10, 19),
        goal_name: "一杯咖啡 ☕".to_string(),
        goal_amount: 30.0,
        goal_started_at: Some(DateTime::new(2026, 10, 19, 13, 42, 12.25)),
        goal_saved: 12.5,
        goal_completed: false,
        last_open_date: Some(Date::new(2026, 11, 10)),
        attendance_month: Some(Date::new(2026, 11, 1)),
        attended_days: 3,
        pending_dates: vec![Date::new(2026, 10, 30), Date::new(2026, 11, 6)],
        auto_start: true,
        topmost: false,
        is_expanded: true,
        mini_left: -500.5,
        mini_top: 24.0,
        panel_left: 800.0,
        panel_top: -90.0,
        ..Settings::default()
    };
    s.work_days[5] = false; // Friday
    s
}

// ---------- settings store ----------

#[test]
fn calendar_roundtrips_in_the_settings_file_and_legacy_defaults_to_cn() {
    let dir = TempDir::new("calendar");
    for (calendar, value) in [(Calendar::CN, "CN"), (Calendar::JP, "JP"), (Calendar::None, "None")] {
        let settings = Settings {
            calendar,
            ..custom_settings()
        };
        save_settings(&dir.0, &settings).unwrap();
        assert_same(&load_settings(&dir.0), &settings);
        assert!(
            fs::read_to_string(dir.file("settings.json"))
                .unwrap()
                .contains(&format!("\"Calendar\":\"{value}\""))
        );
    }
    assert_eq!(parse_settings("{}").unwrap().calendar, Calendar::CN);
    assert_eq!(
        parse_settings(include_str!("data/settings-legacy.json"))
            .unwrap()
            .calendar,
        Calendar::CN
    );
    for value in ["\"jp\"", "\"Unknown\"", "null", "0"] {
        assert!(parse_settings(&format!("{{\"Calendar\":{value}}}")).is_err());
    }
}

#[test]
fn missing_file_returns_defaults_without_creating_files() {
    let dir = TempDir::new("missing");
    let loaded = load_settings(&dir.0);
    assert_same(&loaded, &Settings::default());
    assert_eq!(loaded.monthly_salary, 20000.0);
    assert_eq!(loaded.work_start, hm(10, 30));
    assert!(loaded.mini_left.is_nan());
    assert!(!dir.0.exists());
}

#[test]
fn save_roundtrips_all_settings_in_utf8_and_replaces_existing_file() {
    let dir = TempDir::new("roundtrip");
    let settings = custom_settings();
    save_settings(&dir.0, &settings).unwrap();
    assert_same(&load_settings(&dir.0), &settings);
    let json = String::from_utf8(fs::read(dir.file("settings.json")).unwrap()).expect("UTF-8");
    assert!(json.contains("一杯咖啡"), "{json}");

    save_settings(&dir.0, &Settings::default()).unwrap();
    let loaded = load_settings(&dir.0);
    assert_eq!(loaded.monthly_salary, 20000.0);
    assert_nan_positions(&loaded);
    assert_same(&loaded, &Settings::default());
    assert_eq!(dir.file_count(), 1);
}

#[test]
fn missing_members_keep_defaults_without_overwriting_present_members() {
    for (json, salary, auto_start) in [
        ("{}", 20000.0, false),
        (r#"{"MonthlySalary":42000,"AutoStart":true}"#, 42000.0, true),
    ] {
        let dir = TempDir::new("members");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.file("settings.json"), json).unwrap();
        let loaded = load_settings(&dir.0);
        let expected = Settings {
            monthly_salary: salary,
            auto_start,
            ..Settings::default()
        };
        assert_same(&loaded, &expected);
        assert!(loaded.lunch_enabled, "missing LunchEnabled defaults to on");
        assert!(!dir.file("settings.json.bak").exists(), "{json}");
    }
}

#[test]
fn corrupt_file_is_renamed_to_backup_and_defaults_are_returned() {
    for content in [
        "broken JSON",
        r#"{"MonthlySalary":"#,
        "null",
        r#"{"WorkStart":"invalid duration"}"#,
    ] {
        let dir = TempDir::new("corrupt");
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.file("settings.json");
        let backup = dir.file("settings.json.bak");
        fs::write(&path, content).unwrap();
        fs::write(&backup, "previous corrupt settings").unwrap();
        assert_same(&load_settings(&dir.0), &Settings::default());
        assert!(!path.exists(), "{content}");
        assert_eq!(fs::read_to_string(&backup).unwrap(), content);
        save_settings(&dir.0, &Settings::default()).unwrap();
        assert_eq!(load_settings(&dir.0).monthly_salary, 20000.0);
        assert_eq!(fs::read_to_string(&backup).unwrap(), content);
    }
}

#[test]
fn failed_replacement_preserves_previous_file_and_removes_temporary_file() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let dir = TempDir::new("locked");
    save_settings(&dir.0, &Settings::default()).unwrap();
    let path = dir.file("settings.json");
    let previous = fs::read(&path).unwrap();
    {
        // Readers allowed, but no one may delete or replace the file while it is open.
        let _locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        let changed = Settings {
            monthly_salary: 1.0,
            ..Settings::default()
        };
        assert!(save_settings(&dir.0, &changed).is_err());
    }
    assert_eq!(fs::read(&path).unwrap(), previous);
    assert_eq!(dir.file_count(), 1);
}

// ---------- legacy format ----------

#[test]
fn reads_the_legacy_wpf_file() {
    let s = parse_settings(include_str!("data/settings-legacy.json")).unwrap();
    let mut expected = Settings {
        monthly_salary: 18000.0,
        pay_days_per_month: 21.75,
        work_start: hm(9, 55),
        work_end: hm(18, 30),
        lunch_start: hm(12, 0),
        lunch_end: hm(13, 30),
        lunch_enabled: true,
        alternate_weeks: true,
        // 1793545200000 ms is 2026-11-01 15:00 UTC, which is 2026-11-02 00:00 at +09:00.
        big_week_anchor: Date::new(2026, 11, 2),
        auto_start: true,
        topmost: false,
        is_expanded: true,
        mini_left: -760.666_666_666_666_6,
        mini_top: 812.333_333_333_333_4,
        panel_left: f64::NAN,
        panel_top: f64::NAN,
        ..Settings::default()
    };
    expected.work_days = [false, true, true, true, true, true, false];
    assert_same(&s, &expected);
}

#[test]
fn legacy_weekdays_are_numbers_from_sunday_and_out_of_range_ones_are_ignored() {
    let s = parse_settings(r#"{"WorkDays":[0,6,7,-1]}"#).unwrap();
    assert_eq!(s.work_days, [true, false, false, false, false, false, true]);
}

#[test]
fn format_keeps_legacy_forms_and_round_trips() {
    for settings in [
        Settings::default(),
        custom_settings(),
        Settings {
            work_start: hm(9, 55) + 30,
            ..Settings::default()
        },
    ] {
        let text = format_settings(&settings);
        assert_same(&parse_settings(&text).unwrap(), &settings);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains(r#""WorkStart":"PT"#), "{text}");
        assert!(compact.contains(r#""BigWeekAnchor":"\/Date("#), "{text}");
        assert!(compact.contains(r#""LunchEnabled":"#), "{text}");
    }
    let compact: String = format_settings(&Settings::default())
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(compact.contains(r#""WorkDays":[1,2,3,4,5]"#), "{compact}");
    assert!(compact.contains(r#""MiniLeft":NaN"#), "{compact}");
    assert!(compact.contains(r#""WorkStart":"PT10H30M""#), "{compact}");
}

#[test]
fn savings_fields_roundtrip_including_completed_and_cleared_wishes() {
    let mut settings = custom_settings();
    for completed in [false, true] {
        settings.goal_completed = completed;
        let text = format_settings(&settings);
        assert_same(&parse_settings(&text).unwrap(), &settings);
        let dir = TempDir::new(if completed { "completed-wish" } else { "active-wish" });
        save_settings(&dir.0, &settings).unwrap();
        assert_same(&load_settings(&dir.0), &settings);
        assert!(!dir.file("settings.json.bak").exists());
    }
    assert_same(
        &parse_settings(&format_settings(&Settings::default())).unwrap(),
        &Settings::default(),
    );
}

#[test]
fn missing_new_fields_and_unknown_fields_keep_legacy_files_usable() {
    for json in [
        r#"{"GoalName":"旧愿","GoalAmount":300}"#,
        r#"{"GoalName":"旧愿","GoalAmount":300,"AttendedDays":8,"Extra":{"anything":[1,2]}}"#,
        r#"{"MonthlySalary":4321,"GoalStartedAt":null,"PendingDates":[]}"#,
    ] {
        let dir = TempDir::new("savings-migration");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.file("settings.json"), json).unwrap();
        let loaded = load_settings(&dir.0);
        assert!(loaded.goal_name.is_empty());
        assert_eq!(loaded.goal_amount, 0.0);
        assert_eq!(loaded.goal_started_at, None);
        assert_eq!(loaded.attendance_month, None);
        assert_eq!(loaded.attended_days, 0);
        assert!(!dir.file("settings.json.bak").exists());
        assert!(dir.file("settings.json").exists());
    }
    let partial =
        parse_settings(r#"{"GoalName":"新愿","GoalAmount":200,"GoalStartedAt":{"Date":"2026-11-10","Secs":45000}}"#)
            .unwrap();
    assert_eq!(partial.goal_name, "新愿");
    assert_eq!(partial.goal_saved, 0.0);
    assert!(!partial.goal_completed);
    assert!(partial.pending_dates.is_empty());
}

#[test]
fn savings_parser_validates_new_dates_counts_and_instants() {
    for json in [
        r#"{"GoalStartedAt":{"Date":"2026-02-30","Secs":0}}"#,
        r#"{"GoalStartedAt":{"Date":"2026-11-10","Secs":NaN}}"#,
        r#"{"GoalStartedAt":{"Date":"2026-11-10","Secs":86400}}"#,
        r#"{"GoalStartedAt":{"Date":"2026-11-10"}}"#,
        r#"{"LastOpenDate":"2026-00-10"}"#,
        r#"{"AttendanceMonth":"2026-11-02"}"#,
        r#"{"AttendedDays":-1}"#,
        r#"{"AttendedDays":1.5}"#,
        r#"{"PendingDates":[null]}"#,
    ] {
        assert!(parse_settings(json).is_err(), "{json}");
    }
    let loaded = parse_settings(
        r#"{"GoalName":"新愿","GoalAmount":200,"GoalSaved":NaN,"GoalStartedAt":{"Date":"2026-11-10","Secs":45000},"PendingDates":["2026-11-09","2026-11-06","2026-11-09"]}"#,
    ).unwrap();
    assert_eq!(loaded.goal_saved, 0.0);
    assert_eq!(loaded.pending_dates, [Date::new(2026, 11, 6), Date::new(2026, 11, 9)]);
}

#[test]
fn overtime_settings_round_trip_every_field_kind_and_pay_tier() {
    for pay in [
        Pay::Unpaid,
        Pay::X1,
        Pay::X1_25,
        Pay::X1_35,
        Pay::X1_5,
        Pay::X2,
        Pay::X3,
    ] {
        let date = Date::new(2026, 11, 11);
        for kind in [
            DayChangeKind::Work(pay),
            DayChangeKind::Rest,
            DayChangeKind::NoMakeUp,
            DayChangeKind::OffNow,
        ] {
            for off_at in [None, Some(0), Some(hm(15, 0)), Some(86400)] {
                if kind == DayChangeKind::OffNow && off_at.is_none() {
                    continue;
                }
                let settings = Settings {
                    day_changes: [(date, DayChange { kind, off_at })].into(),
                    answered_off: Some(date),
                    overtime: Some(Overtime {
                        date,
                        start: 72000.25,
                        pay,
                    }),
                    overtime_day: Some(date),
                    today_date: Some(date),
                    today_extra: 123.45,
                    today_unpaid_secs: 3600.5,
                    attendance_month: Some(Date::new(2026, 11, 1)),
                    month_extra: 678.9,
                    month_unpaid_secs: 7200.75,
                    last_overtime_pay: Some(pay),
                    last_rest_day_pay: Some(pay),
                    ..Settings::default()
                };
                let text = format_settings(&settings);
                assert_same(&parse_settings(&text).unwrap(), &settings);
            }
        }
    }
    assert_same(
        &parse_settings(&format_settings(&Settings::default())).unwrap(),
        &Settings::default(),
    );
}

#[test]
fn settings_without_overtime_fields_keep_their_defaults() {
    let loaded = parse_settings(r#"{"MonthlySalary":1234,"LastOpenDate":"2026-11-11"}"#).unwrap();
    assert_same(
        &loaded,
        &Settings {
            monthly_salary: 1234.0,
            last_open_date: Some(Date::new(2026, 11, 11)),
            ..Settings::default()
        },
    );
}

#[test]
fn pay_values_are_unpaid_or_one_of_six_numeric_tiers() {
    for (value, pay) in [
        (r#""unpaid""#, Pay::Unpaid),
        ("1", Pay::X1),
        ("1.25", Pay::X1_25),
        ("1.35", Pay::X1_35),
        ("1.5", Pay::X1_5),
        ("2", Pay::X2),
        ("3", Pay::X3),
        ("1e0", Pay::X1),
    ] {
        let json = format!(r#"{{"LastOvertimePay":{value},"LastRestDayPay":{value}}}"#);
        let settings = parse_settings(&json).unwrap();
        assert_eq!(settings.last_overtime_pay, Some(pay));
        assert_eq!(settings.last_rest_day_pay, Some(pay));
    }
    for value in [
        "0",
        "1.1",
        "4",
        "-1",
        "NaN",
        "INF",
        r#""1.5""#,
        r#""other""#,
        "true",
        "null",
        "{}",
        "[]",
    ] {
        let json = format!(
            r#"{{"LastOvertimePay":{value},"LastRestDayPay":{value},"DayChanges":[{{"Date":"2026-11-11","Kind":"Work","Pay":{value}}}],"Overtime":{{"Date":"2026-11-11","Start":72000,"Pay":{value}}}}}"#
        );
        let settings = parse_settings(&json).unwrap();
        assert_eq!(settings.last_overtime_pay, None, "{value}");
        assert_eq!(settings.last_rest_day_pay, None, "{value}");
        assert!(settings.day_changes.is_empty(), "{value}");
        assert_eq!(settings.overtime, None, "{value}");
    }
}

#[test]
fn later_day_changes_replace_earlier_entries_for_the_same_date() {
    let loaded = parse_settings(
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"Rest"},{"Date":"2026-11-12","Kind":"NoMakeUp"},{"Date":"2026-11-11","Kind":"Work","Pay":2,"OffAt":54000}]}"#,
    ).unwrap();
    assert_eq!(loaded.day_changes.len(), 2);
    assert_eq!(
        loaded.day_changes[&Date::new(2026, 11, 11)],
        DayChange {
            kind: DayChangeKind::Work(Pay::X2),
            off_at: Some(54000)
        }
    );
    assert_same(&parse_settings(&format_settings(&loaded)).unwrap(), &loaded);
    let loaded = parse_settings(
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"Rest"},{"Date":"2026-11-11","Kind":"Work","Pay":4}]}"#,
    )
    .unwrap();
    assert!(loaded.day_changes.is_empty());
}

#[test]
fn overtime_settings_validate_dates_times_and_totals() {
    for json in [
        r#"{"AnsweredOff":"2026-02-30"}"#,
        r#"{"OvertimeDay":"2026-13-01"}"#,
        r#"{"TodayDate":"2026-00-11"}"#,
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"OffNow"}]}"#,
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"Work","Pay":1,"OffAt":86401}]}"#,
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"Work","Pay":1,"OffAt":-1}]}"#,
        r#"{"DayChanges":[{"Date":"2026-11-11","Kind":"Work","Pay":1,"OffAt":1.5}]}"#,
        r#"{"Overtime":{"Date":"2026-02-30","Start":72000,"Pay":1}}"#,
        r#"{"Overtime":{"Date":"2026-11-11","Start":-1,"Pay":1}}"#,
        r#"{"Overtime":{"Date":"2026-11-11","Start":86400,"Pay":1}}"#,
        r#"{"Overtime":{"Date":"2026-11-11","Start":NaN,"Pay":1}}"#,
    ] {
        assert!(parse_settings(json).is_err(), "{json}");
    }
    let loaded =
        parse_settings(r#"{"TodayExtra":NaN,"TodayUnpaidSecs":-1,"MonthExtra":INF,"MonthUnpaidSecs":-INF}"#).unwrap();
    assert_eq!(
        (
            loaded.today_extra,
            loaded.today_unpaid_secs,
            loaded.month_extra,
            loaded.month_unpaid_secs
        ),
        (0.0, 0.0, 0.0, 0.0)
    );
}

// ---------- auto-start ----------

const EXE: &str = r"C:\Program Files\牛马\NiuMa.exe";

#[test]
fn command_quotes_executable_and_matches_case_insensitively() {
    let exe = Path::new(EXE);
    assert_eq!(autostart_command(exe), "\"C:\\Program Files\\牛马\\NiuMa.exe\"");
    assert!(autostart_matches(Some(&autostart_command(exe)), exe));
    assert!(autostart_matches(
        Some(&autostart_command(Path::new(&EXE.to_uppercase()))),
        exe
    ));
}

#[test]
fn missing_or_unrelated_run_value_is_not_enabled() {
    let exe = Path::new(EXE);
    let with_argument = format!("{} --other", autostart_command(exe));
    for value in [
        None,
        Some(""),
        Some("\"C:\\Other\\NiuMa.exe\""),
        Some(with_argument.as_str()),
    ] {
        assert!(!autostart_matches(value, exe), "{value:?}");
    }
}

// ---------- screen placement ----------

const AREAS: [Area; 2] = [
    Area {
        left: 0.0,
        top: 0.0,
        width: 1920.0,
        height: 1040.0,
    },
    Area {
        left: -1280.0,
        top: -200.0,
        width: 1280.0,
        height: 1000.0,
    },
];

#[test]
fn at_least_half_visible_on_one_monitor_keeps_position() {
    for (left, top) in [
        (100.0, 100.0),
        (1820.0, 100.0),
        (100.0, 990.0),
        (-1280.0, -200.0),
        (-1380.0, 0.0),
    ] {
        assert_eq!(ensure_on_screen(left, top, 200.0, 100.0, &AREAS, 0), (left, top));
    }
}

#[test]
fn offscreen_or_nonfinite_position_moves_to_primary_bottom_right() {
    for (left, top) in [
        (1821.0, 100.0),
        (100.0, 991.0),
        (5000.0, 100.0),
        (f64::NAN, 100.0),
        (100.0, f64::NAN),
        (f64::INFINITY, 100.0),
    ] {
        assert_eq!(
            ensure_on_screen(left, top, 200.0, 100.0, &AREAS, 0),
            (1696.0, 916.0),
            "{left},{top}"
        );
    }
}

#[test]
fn primary_area_can_have_negative_origin_and_fractional_dips() {
    assert_eq!(
        ensure_on_screen(f64::NAN, 0.0, 200.0, 100.0, &AREAS, 1),
        (-224.0, 676.0)
    );
    let areas = [Area {
        left: 0.0,
        top: 0.0,
        width: 1536.0,
        height: 832.0,
    }];
    assert_eq!(
        ensure_on_screen(f64::NAN, 0.0, 200.5, 100.25, &areas, 0),
        (1311.5, 707.75)
    );
}

#[test]
fn visibility_is_not_combined_across_different_monitors() {
    let areas = [
        Area {
            left: 0.0,
            top: 0.0,
            width: 400.0,
            height: 400.0,
        },
        Area {
            left: 400.0,
            top: 0.0,
            width: 400.0,
            height: 400.0,
        },
    ];
    assert_eq!(ensure_on_screen(-100.0, 0.0, 1000.0, 100.0, &areas, 0), (0.0, 276.0));
}

#[test]
fn invalid_dimensions_and_oversized_windows_do_not_panic() {
    assert_eq!(
        ensure_on_screen(f64::NAN, 0.0, f64::NAN, -10.0, &AREAS, 0),
        (1896.0, 1016.0)
    );
    assert_eq!(ensure_on_screen(f64::NAN, 0.0, 4000.0, 3000.0, &AREAS, 0), (0.0, 0.0));
}

#[test]
fn restores_wpf_panel_from_the_users_mini_pair_with_its_bottom_fixed() {
    let settings =
        parse_settings(r#"{"IsExpanded":true,"MiniLeft":-760.67,"MiniTop":593.33,"PanelLeft":NaN,"PanelTop":NaN}"#)
            .unwrap();
    let areas = [Area {
        left: -1280.0,
        top: 0.0,
        width: 1280.0,
        height: 1200.0,
    }];
    let (left, top) = niuma::platform::restore_position(&settings, &areas, 0);
    assert_eq!(left, -760.67);
    assert!((top - 631.33).abs() < 1e-9);
    assert!((top + 472.0 - (593.33 + 510.0)).abs() < 1e-9);
}

#[test]
fn restores_wpf_mini_with_its_bottom_fixed_even_when_the_hidden_panel_is_offscreen() {
    let settings =
        parse_settings(r#"{"IsExpanded":false,"MiniLeft":100.5,"MiniTop":20.25,"PanelLeft":NaN,"PanelTop":NaN}"#)
            .unwrap();
    let (left, panel_top) = niuma::platform::restore_position(&settings, &AREAS, 0);
    assert_eq!((left, panel_top), (100.5, -259.75));
    assert_eq!(panel_top + 304.0, 44.25);
    assert_eq!(panel_top + 472.0, 20.25 + 192.0);
}

#[test]
fn restores_rust_written_positions_exactly_in_both_modes() {
    for is_expanded in [false, true] {
        let saved = Settings {
            is_expanded,
            panel_left: -760.67,
            panel_top: 100.25,
            mini_left: -760.67,
            mini_top: 404.25,
            ..Settings::default()
        };
        let settings = parse_settings(&format_settings(&saved)).unwrap();
        assert_eq!(
            niuma::platform::restore_position(&settings, &AREAS, 0),
            (-760.67, 100.25),
            "expanded={is_expanded}"
        );
    }
}

#[test]
fn unsaved_and_mostly_invisible_positions_fall_back_using_the_visible_view() {
    for is_expanded in [false, true] {
        for (mini_left, mini_top, panel_left, panel_top) in [
            (f64::NAN, f64::NAN, f64::NAN, f64::NAN),
            (5000.0, 0.0, f64::NAN, f64::NAN),
            (5000.0, 304.0, 5000.0, 0.0),
        ] {
            let settings = Settings {
                is_expanded,
                mini_left,
                mini_top,
                panel_left,
                panel_top,
                ..Settings::default()
            };
            let (left, panel_top) = niuma::platform::restore_position(&settings, &AREAS, 0);
            let visible_top = panel_top + if is_expanded { 0.0 } else { 304.0 };
            let visible_height = if is_expanded { 472.0 } else { 168.0 };
            assert_eq!(left, 1920.0 - 360.0 - 24.0);
            assert_eq!(visible_top, 1040.0 - visible_height - 24.0);
        }
    }
}

#[test]
fn unplugged_secondary_and_reduced_resolution_use_primary_margin() {
    let primary = &AREAS[..1];
    assert_eq!(
        ensure_on_screen(-1000.0, 100.0, 360.0, 168.0, &AREAS, 0),
        (-1000.0, 100.0)
    );
    assert_eq!(
        ensure_on_screen(-1000.0, 100.0, 360.0, 168.0, primary, 0),
        (1536.0, 848.0)
    );
    let reduced = [Area {
        width: 1280.0,
        height: 720.0,
        ..AREAS[0]
    }];
    assert_eq!(
        ensure_on_screen(1536.0, 848.0, 360.0, 168.0, &reduced, 0),
        (896.0, 528.0)
    );
}

#[test]
fn mixed_dpi_visibility_uses_physical_view_size_in_legacy_units() {
    // A 200% view on a secondary monitor, with settings measured at the primary's 150% scale.
    let ratio = 2.0 / 1.5;
    let width = 360.0 * ratio;
    let height = 168.0 * ratio;
    assert_eq!(
        ensure_on_screen(-1280.0 - width / 2.0, 0.0, width, height, &AREAS, 0),
        (-1280.0 - width / 2.0, 0.0)
    );
    assert_ne!(
        ensure_on_screen(-1280.0 - width / 2.0 - 1.0, 0.0, width, height, &AREAS, 0),
        (-1280.0 - width / 2.0 - 1.0, 0.0)
    );
}
