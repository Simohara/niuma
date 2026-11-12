//! Ticket 25: public holidays, make-up workdays, the reminder before a holiday, the data file.
#![allow(clippy::unwrap_used)]

use niuma::platform::{
    builtin_holidays, format_holidays, load_holidays, parse_holidays, parse_jp_year, parse_year, save_holidays,
};
use niuma::salary::{Calendar, Date, DateTime, Holidays, Settings, WorkState, compute, compute_with, hm};
use niuma::scene::{Font, Id, Kind, Scene, TextMeasure};
use niuma::widget::{Now, Pointer, TrayCommand, Widget, WindowOp};

/// 09:00–18:00, lunch 12:00–13:00, Monday to Friday, 22 pay days: 1000 a day.
fn settings() -> Settings {
    Settings {
        monthly_salary: 22000.0,
        pay_days_per_month: 22.0,
        work_start: hm(9, 0),
        work_end: hm(18, 0),
        lunch_end: hm(13, 0),
        is_expanded: true,
        ..Settings::default()
    }
}

fn holidays(days: &[(Date, Option<&str>)]) -> Holidays {
    let mut holidays = Holidays::default();
    for (date, name) in days {
        holidays.set(*date, name.map(str::to_string));
    }
    holidays
}

#[test]
fn a_holiday_earns_nothing_and_a_make_up_day_earns_a_full_day() {
    let data = builtin_holidays(Calendar::CN);
    // Thursday 2026-10-01, 国庆节, at 20:00.
    let s = compute_with(&settings(), &data, DateTime::new(2026, 10, 1, 20, 0, 0.0));
    assert_eq!((s.state, s.is_workday), (WorkState::DayOff, false));
    assert_eq!((s.earned_today, s.daily_full), (0.0, 0.0));
    // Saturday 2026-10-10, a make-up workday, after work: a full day, even with weekends off.
    let s = compute_with(&settings(), &data, DateTime::new(2026, 10, 10, 20, 0, 0.0));
    assert_eq!((s.state, s.is_workday), (WorkState::AfterWork, true));
    assert_eq!(s.earned_today, 1000.0);
    // The month total follows: before the 10th, October has 1–7 off and the 8th and 9th worked.
    assert_eq!(s.month_total, 3000.0);
    // The schedule alone counts 7 weekdays before the 10th, and rests on the Saturday.
    let plain = compute(&settings(), DateTime::new(2026, 10, 10, 20, 0, 0.0));
    assert_eq!((plain.state, plain.month_total), (WorkState::DayOff, 7000.0));
    // A make-up Saturday is a workday on a small week of alternating weeks, too.
    let alternate = Settings {
        alternate_weeks: true,
        big_week_anchor: Date::new(2026, 10, 12),
        ..settings()
    };
    let at = DateTime::new(2026, 10, 10, 10, 0, 0.0);
    assert_eq!(compute(&alternate, at).state, WorkState::DayOff);
    assert_eq!(compute_with(&alternate, &data, at).state, WorkState::Working);
}

#[test]
fn a_year_without_data_follows_the_schedule() {
    let data = builtin_holidays(Calendar::CN);
    for (month, day) in [(1, 1), (5, 3), (10, 1), (10, 9)] {
        let at = DateTime::new(2029, month, day, 10, 0, 0.0);
        assert_eq!(compute_with(&settings(), &data, at), compute(&settings(), at));
    }
}

#[test]
fn the_built_in_years_match_the_notices() {
    let data = builtin_holidays(Calendar::CN);
    let off = |year| {
        data.days()
            .filter(|(date, name)| date.year == year && name.is_some())
            .count()
    };
    let work = |year| {
        data.days()
            .filter(|(date, name)| date.year == year && name.is_none())
            .count()
    };
    // 2026: 3 + 9 + 3 + 5 + 3 + 3 + 7 days off, 6 make-up days. 2027: 3 + 9 + 3 + 5 + 1 + 1 + 7 and 5.
    assert_eq!((off(2026), work(2026)), (33, 6));
    assert_eq!((off(2027), work(2027)), (29, 5));
    assert_eq!(data.holiday(Date::new(2027, 2, 13)), Some("春节"));
    assert_eq!(data.holiday(Date::new(2027, 2, 14)), None);
    assert_eq!(data.last_year(), Some(2027));
}

#[test]
fn japanese_built_in_years_match_the_cabinet_office_dates() {
    let data = builtin_holidays(Calendar::JP);
    assert_eq!(data.days().filter(|(date, _)| date.year == 2026).count(), 18);
    assert_eq!(data.days().filter(|(date, _)| date.year == 2027).count(), 17);
    assert_eq!(data.days().count(), 35);
    assert!(
        data.days()
            .all(|(_, name)| name.is_some_and(|name| !name.trim().is_empty()))
    );
    assert_eq!(data.holiday(Date::new(2026, 5, 6)), Some("憲法記念日 振替休日"));
    assert_eq!(data.holiday(Date::new(2026, 9, 22)), Some("国民の休日"));
    assert_eq!(data.holiday(Date::new(2027, 3, 22)), Some("春分の日 振替休日"));
}

fn jp_source() -> String {
    let days = (1..=10).map(|day| format!("\"2027-01-{day:02}\":\"休日 {day}\""));
    format!("{{{}}}", days.collect::<Vec<_>>().join(","))
}

#[test]
fn jp_updater_converts_a_valid_year_without_changing_names() {
    let data = parse_jp_year(&jp_source(), 2027).unwrap();
    assert_eq!(data.days().count(), 10);
    assert!(data.days().all(|(date, name)| date.year == 2027 && name.is_some()));
    assert_eq!(data.holiday(Date::new(2027, 1, 1)), Some("休日 1"));
    assert_eq!(parse_holidays(&format_holidays(&data)), Some(data));
}

#[test]
fn jp_updater_rejects_invalid_objects_names_dates_and_short_years() {
    let valid = jp_source();
    for text in [
        "[]".to_string(),
        "{}".to_string(),
        "<html>404</html>".to_string(),
        valid.replacen("2027-01-01", "2026-01-01", 1),
        valid.replacen("2027-01-01", "2027-02-30", 1),
        valid.replacen("2027-01-01", "2027-1-1", 1),
        valid.replacen("\"休日 1\"", "\" \"", 1),
        valid.replacen("\"休日 1\"", "null", 1),
        valid.replacen("\"休日 1\"", "1", 1),
        valid.replacen("\"休日 1\"", "false", 1),
        valid.replacen("\"2027-01-01\":\"休日 1\",", "", 1),
        valid.replacen("2027-01-01", "2027-01-02", 1),
        format!("{valid} trailing"),
    ] {
        assert_eq!(parse_jp_year(&text, 2027), None, "{text}");
    }
    assert_eq!(parse_jp_year(&valid, 2028), None);
}

#[test]
fn calendar_loading_and_saving_keep_country_files_separate() {
    let dir = std::env::temp_dir().join(format!("niuma-calendars-test-{}", std::process::id()));
    let cn = holidays(&[(Date::new(2028, 1, 1), Some("元旦"))]);
    let jp = holidays(&[(Date::new(2028, 1, 2), Some("休日"))]);
    save_holidays(&dir, Calendar::CN, &cn).unwrap();
    save_holidays(&dir, Calendar::JP, &jp).unwrap();
    let cn_file = std::fs::read(dir.join("holidays.json")).unwrap();
    let jp_file = std::fs::read(dir.join("holidays-jp.json")).unwrap();
    let loaded_cn = load_holidays(&dir, Calendar::CN);
    let loaded_jp = load_holidays(&dir, Calendar::JP);
    assert_eq!(loaded_cn.holiday(Date::new(2028, 1, 1)), Some("元旦"));
    assert_eq!(loaded_cn.holiday(Date::new(2028, 1, 2)), None);
    assert_eq!(loaded_jp.holiday(Date::new(2028, 1, 1)), None);
    assert_eq!(loaded_jp.holiday(Date::new(2028, 1, 2)), Some("休日"));
    assert_eq!(loaded_jp.holiday(Date::new(2027, 1, 1)), Some("元日"));
    assert_eq!(loaded_cn.holiday(Date::new(2027, 1, 1)), Some("元旦"));
    assert_eq!(builtin_holidays(Calendar::None), Holidays::default());
    assert_eq!(load_holidays(&dir, Calendar::None), Holidays::default());
    assert!(save_holidays(&dir, Calendar::None, &jp).is_err());
    assert_eq!(std::fs::read(dir.join("holidays.json")).unwrap(), cn_file);
    assert_eq!(std::fs::read(dir.join("holidays-jp.json")).unwrap(), jp_file);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_reminder_runs_from_three_days_before_to_the_eve() {
    let data = builtin_holidays(Calendar::CN);
    // 元旦 2027 starts on Friday 2027-01-01.
    assert_eq!(data.upcoming(Date::new(2026, 12, 28)), None);
    assert_eq!(data.upcoming(Date::new(2026, 12, 29)), Some((3, "元旦")));
    assert_eq!(data.upcoming(Date::new(2026, 12, 30)), Some((2, "元旦")));
    assert_eq!(data.upcoming(Date::new(2026, 12, 31)), Some((1, "元旦")));
    for day in 1..=4 {
        assert_eq!(data.upcoming(Date::new(2027, 1, day)), None);
    }
    // The first day after 中秋节 2026 is three days before 国庆节.
    assert_eq!(data.upcoming(Date::new(2026, 9, 27)), None);
    assert_eq!(data.upcoming(Date::new(2026, 9, 28)), Some((3, "国庆节")));
}

#[test]
fn a_valid_file_extends_the_built_in_data_and_a_broken_one_is_ignored() {
    let dir = std::env::temp_dir().join(format!("niuma-holidays-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("holidays.json");
    assert_eq!(load_holidays(&dir, Calendar::CN), builtin_holidays(Calendar::CN));

    // A new year, and an override of a built-in date.
    std::fs::write(
        &file,
        r#"{"year":2028,"days":[{"name":"元旦","date":"2028-01-01","isOffDay":true},
            {"date":"2026-10-01","isOffDay":false,"note":"ignored"}]}"#,
    )
    .unwrap();
    let data = load_holidays(&dir, Calendar::CN);
    assert_eq!(data.holiday(Date::new(2028, 1, 1)), Some("元旦"));
    assert_eq!(data.holiday(Date::new(2026, 10, 1)), None);
    assert_eq!(data.holiday(Date::new(2026, 10, 2)), Some("国庆节"));
    assert_eq!(data.last_year(), Some(2028));

    for broken in [
        "",
        "not json",
        r#"{"days":[{"name":"元旦","date":"2028-01-01"}]}"#,
        r#"{"days":[{"name":"元旦","date":"2028-02-30","isOffDay":true}]}"#,
        r#"{"days":[{"name":"元旦","date":"2028-1-1","isOffDay":true}]}"#,
        r#"{"days":[{"name":"","date":"2028-01-01","isOffDay":true}]}"#,
        r#"{"days":[{"date":"2028-01-01","isOffDay":true}]}"#,
        r#"{"days":[{"name":"元旦","date":"2028-01-01","isOffDay":true},]}"#,
        r#"{"days":{}}"#,
    ] {
        assert_eq!(parse_holidays(broken), None, "{broken}");
        std::fs::write(&file, broken).unwrap();
        assert_eq!(
            load_holidays(&dir, Calendar::CN),
            builtin_holidays(Calendar::CN),
            "{broken}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();

    // What is written reads back the same.
    assert_eq!(
        parse_holidays(&format_holidays(&builtin_holidays(Calendar::CN))),
        Some(builtin_holidays(Calendar::CN))
    );
}

#[test]
fn the_updater_accepts_only_the_arrangement_of_the_year_asked_for() {
    // A year file as the source serves it.
    let served = r#"{
        "$schema": "https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/schema.json",
        "year": 2028,
        "papers": ["https://www.gov.cn/"],
        "days": [
            {"name": "元旦", "date": "2027-12-31", "isOffDay": false},
            {"name": "元旦", "date": "2028-01-01", "isOffDay": true}
        ]
    }"#;
    let year = parse_year(served, 2028).unwrap();
    assert_eq!(year.holiday(Date::new(2028, 1, 1)), Some("元旦"));
    assert_eq!(year.days().count(), 2);
    // Another year's file, an error page, an empty arrangement, only make-up days.
    assert_eq!(parse_year(served, 2029), None);
    assert_eq!(parse_year(served, 2027), None);
    assert_eq!(parse_year("<html>404</html>", 2028), None);
    assert_eq!(parse_year(r#"{"year":2028,"days":[]}"#, 2028), None);
    assert_eq!(
        parse_year(
            r#"{"days":[{"name":"元旦","date":"2028-01-02","isOffDay":false}]}"#,
            2028
        ),
        None
    );
}

// ---------- the panel ----------

struct Half;
impl TextMeasure for Half {
    fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

fn at(date: Date, mono: f64) -> Now {
    Now {
        wall: DateTime { date, secs: 36000.0 },
        mono,
    }
}

fn text(scene: &Scene, id: Id) -> Option<(String, Font)> {
    scene.find(id).find_map(|item| match &item.kind {
        Kind::Text { text, font, .. } => Some((text.clone(), *font)),
        _ => None,
    })
}

fn panel(data: Holidays, date: Date) -> Widget {
    let mut widget = Widget::new(settings(), Box::new(Half), at(date, 0.0));
    widget.set_holidays(data, at(date, 0.0));
    widget.take_ops();
    widget
}

#[test]
fn the_panel_names_the_coming_holiday_and_the_holiday_itself() {
    let line = |date| {
        text(
            &panel(builtin_holidays(Calendar::CN), date).scene(at(date, 0.0)),
            Id::HolidayLine,
        )
    };
    assert_eq!(line(Date::new(2026, 12, 28)), None);
    assert_eq!(
        line(Date::new(2026, 12, 29)),
        Some(("· 再熬 3 天放元旦".to_string(), Font::Ui))
    );
    assert_eq!(
        line(Date::new(2026, 12, 31)),
        Some(("· 再熬 1 天放元旦".to_string(), Font::Ui))
    );
    assert_eq!(line(Date::new(2027, 1, 1)), None);

    // On the holiday the rest line names it; a weekend stays a rest day.
    let rest = |date| {
        text(
            &panel(builtin_holidays(Calendar::CN), date).scene(at(date, 0.0)),
            Id::RestText,
        )
    };
    assert_eq!(
        rest(Date::new(2027, 1, 1)),
        Some(("元旦 · 别回消息".to_string(), Font::Ui))
    );
    assert_eq!(
        rest(Date::new(2026, 12, 26)),
        Some(("休息日 · 别回消息".to_string(), Font::Ui))
    );

    // A name from a file with characters outside the interface font is set like typed text, and cut.
    let date = Date::new(2026, 11, 11);
    let data = holidays(&[(Date::new(2026, 11, 13), Some("公司团建日以及其他安排"))]);
    assert_eq!(
        text(&panel(data, date).scene(at(date, 0.0)), Id::HolidayLine),
        Some(("· 再熬 2 天放公司团建日以及其".to_string(), Font::Typed))
    );

    // The mini view shows none of this.
    let mut mini = Widget::new(
        Settings {
            is_expanded: false,
            ..settings()
        },
        Box::new(Half),
        at(Date::new(2026, 12, 29), 0.0),
    );
    mini.set_holidays(builtin_holidays(Calendar::CN), at(Date::new(2026, 12, 29), 0.0));
    assert_eq!(
        mini.scene(at(Date::new(2026, 12, 29), 0.0))
            .find(Id::HolidayLine)
            .count(),
        0
    );
}

#[test]
fn the_japanese_calendar_reminds_three_days_before_coming_of_age_day() {
    let date = Date::new(2027, 1, 8);
    let mut widget = Widget::new(
        Settings {
            calendar: Calendar::JP,
            ..settings()
        },
        Box::new(Half),
        at(date, 0.0),
    );
    widget.set_holidays(builtin_holidays(Calendar::JP), at(date, 0.0));
    assert_eq!(
        text(&widget.scene(at(date, 0.0)), Id::HolidayLine).unwrap().0,
        "· 再熬 3 天放成人の日"
    );
}

#[test]
fn japanese_substitute_names_show_only_the_last_suffix() {
    let date = Date::new(2027, 3, 19);
    let mut widget = Widget::new(
        Settings {
            calendar: Calendar::JP,
            ..settings()
        },
        Box::new(Half),
        at(date, 0.0),
    );
    // Multiple spaces prove the last suffix is selected before the eight-character cut.
    widget.set_holidays(
        holidays(&[(Date::new(2027, 3, 22), Some("春分の日 その他 振替休日"))]),
        at(date, 0.0),
    );
    assert_eq!(
        text(&widget.scene(at(date, 0.0)), Id::HolidayLine).unwrap().0,
        "· 再熬 3 天放振替休日"
    );
    let date = Date::new(2026, 5, 6);
    widget.set_holidays(builtin_holidays(Calendar::JP), at(date, 1.0));
    assert_eq!(
        text(&widget.scene(at(date, 1.0)), Id::RestText).unwrap().0,
        "振替休日 · 别回消息"
    );
    assert_eq!(widget.settings().calendar, Calendar::JP);
}

#[test]
fn no_calendar_has_no_holiday_line_click_target_or_update_status() {
    for date in [Date::new(2026, 12, 29), Date::new(2028, 1, 1)] {
        let mut widget = Widget::new(
            Settings {
                calendar: Calendar::None,
                ..settings()
            },
            Box::new(Half),
            at(date, 0.0),
        );
        widget.set_holidays(builtin_holidays(Calendar::None), at(date, 0.0));
        widget.take_ops();
        assert_eq!(widget.scene(at(date, 0.0)).find(Id::HolidayLine).count(), 0);
        widget.pointer(Pointer::Down, 120.0, 76.0, at(date, 0.0));
        widget.pointer(Pointer::Up, 120.0, 76.0, at(date, 0.0));
        widget.tray(TrayCommand::UpdateHolidays, at(date, 0.0));
        assert!(widget.take_ops().is_empty());
        assert_eq!(widget.scene(at(date, 0.0)).find(Id::HolidayLine).count(), 0);
        for ok in [false, true] {
            widget.update_finished(ok, at(date, 1.0));
            assert_eq!(widget.scene(at(date, 1.0)).find(Id::HolidayLine).count(), 0);
        }
    }
}

#[test]
fn a_holiday_stops_the_money_in_the_widget() {
    // Thursday 2026-10-01 at 10:00: a working hour by the schedule.
    let date = Date::new(2026, 10, 1);
    let mut widget = Widget::new(settings(), Box::new(Half), at(date, 0.0));
    assert!(widget.scene(at(date, 0.0)).find(Id::RestText).count() == 0);
    widget.set_holidays(builtin_holidays(Calendar::CN), at(date, 0.0));
    assert_eq!(
        text(&widget.scene(at(date, 0.0)), Id::RestText).unwrap().0,
        "国庆节 · 别回消息"
    );
    // It stays so after the next second's settle.
    widget.tick(Now {
        wall: DateTime { date, secs: 36001.0 },
        mono: 1.0,
    });
    assert!(widget.scene(at(date, 1.0)).find(Id::TimelineTrack).count() == 0);
}

#[test]
fn stale_data_asks_for_an_update_and_shows_how_it_ended() {
    // Data to the end of 2026. 2026-12-01 + 30 days is still 2026; a day later it is not.
    let data = || holidays(&[(Date::new(2026, 10, 1), Some("国庆节"))]);
    let fresh = Date::new(2026, 12, 1);
    assert_eq!(
        panel(data(), fresh).scene(at(fresh, 0.0)).find(Id::HolidayLine).count(),
        0
    );
    // Without any data there is nothing to ask for.
    let date = Date::new(2026, 12, 2);
    let bare = Widget::new(settings(), Box::new(Half), at(date, 0.0));
    assert_eq!(bare.scene(at(date, 0.0)).find(Id::HolidayLine).count(), 0);

    let mut widget = panel(data(), date);
    let scene = widget.scene(at(date, 0.0));
    assert_eq!(text(&scene, Id::HolidayLine).unwrap().0, "· 点此更新假期表");
    // A click on the line starts the updater, once.
    // The line starts 6 after the 14 characters of the date: x 113.5, on the row at 68.
    let (x, y) = (120.0, 76.0);
    for _ in 0..2 {
        widget.pointer(Pointer::Down, x, y, at(date, 0.0));
        widget.pointer(Pointer::Up, x, y, at(date, 0.0));
    }
    assert_eq!(widget.take_ops(), vec![WindowOp::UpdateHolidays]);
    assert_eq!(
        text(&widget.scene(at(date, 0.5)), Id::HolidayLine).unwrap().0,
        "· 更新中…"
    );
    // It failed: said for 5 s, then the line asks again.
    widget.update_finished(false, at(date, 2.0));
    assert_eq!(
        text(&widget.scene(at(date, 6.9)), Id::HolidayLine).unwrap().0,
        "· 假期表更新失败"
    );
    assert_eq!(
        text(&widget.scene(at(date, 7.0)), Id::HolidayLine).unwrap().0,
        "· 点此更新假期表"
    );
    // The tray item does the same. It worked: new data, said for 5 s, then nothing is left to say.
    widget.tray(TrayCommand::UpdateHolidays, at(date, 8.0));
    assert_eq!(widget.take_ops(), vec![WindowOp::UpdateHolidays]);
    widget.set_holidays(builtin_holidays(Calendar::CN), at(date, 9.0));
    widget.update_finished(true, at(date, 9.0));
    assert_eq!(
        text(&widget.scene(at(date, 9.0)), Id::HolidayLine).unwrap().0,
        "· 假期表已更新"
    );
    assert_eq!(widget.scene(at(date, 14.0)).find(Id::HolidayLine).count(), 0);
}
