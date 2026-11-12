//! Platform in the spec: settings file, auto-start, screen placement, tray icon, single instance.
//! Each concern is split into a pure part (testable without touching the system) and a thin system part.

use crate::salary::{Calendar, Date, DateTime, DayChange, DayChangeKind, Holidays, Overtime, Pay, Settings};
use crate::scene::{MINI_HEIGHT, PANEL_HEIGHT, WIDTH};
use crate::strings::Language;
use crate::widget::TrayCommand;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, STILL_ACTIVE};
use windows::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::core::PWSTR;

pub use kit::platform::{
    Area, InvalidSettings, Reader, autostart_command, autostart_matches, data_dir, ensure_on_screen, quote, read,
    work_areas, write_atomic,
};

const ID: &str = "NiuMaEncourager";

// ---------- settings file ----------

/// Parses the legacy file written by .NET's DataContractJsonSerializer for the C# `AppSettings`.
/// Its quirks: a bare `NaN` for unsaved positions (not valid JSON), time spans as ISO 8601 durations
/// (`"PT9H55M"`), dates as `"\/Date(1793545200000+0900)\/"` (the date is the local date at that offset),
/// weekdays as numbers with 0 = Sunday (out-of-range numbers are ignored).
/// Missing fields take defaults; missing attendance is migrated by [`crate::salary::settle`].
/// A wish without its creation instant is cleared. Unknown fields are ignored.
/// The new lunch switch is the field `LunchEnabled`.
pub fn parse_settings(json: &str) -> Result<Settings, InvalidSettings> {
    let mut reader = Reader(json.trim_start_matches('\u{feff}'));
    let mut settings = Settings::default();
    reader.require('{')?;
    if !reader.take('}') {
        loop {
            let key = reader.string()?;
            reader.require(':')?;
            let value = reader.value(0)?;
            match key.as_str() {
                "Language" => {
                    settings.language = Language::parse(&Reader(value).string()?).ok_or(InvalidSettings)?;
                }
                "Calendar" => {
                    settings.calendar = match Reader(value).string()?.as_str() {
                        "CN" => Calendar::CN,
                        "JP" => Calendar::JP,
                        "None" => Calendar::None,
                        _ => return Err(InvalidSettings),
                    };
                }
                "MonthlySalary" => settings.monthly_salary = number(value)?,
                "PayDaysPerMonth" => settings.pay_days_per_month = number(value)?,
                "GoalAmount" => settings.goal_amount = number(value)?,
                "GoalStartedAt" => settings.goal_started_at = optional_instant(value)?,
                "GoalSaved" => settings.goal_saved = number(value)?,
                "GoalCompleted" => settings.goal_completed = boolean(value)?,
                "LastOpenDate" => settings.last_open_date = optional_date(value)?,
                "AttendanceMonth" => {
                    settings.attendance_month = optional_date(value)?;
                    if settings.attendance_month.is_some_and(|date| date.day != 1) {
                        return Err(InvalidSettings);
                    }
                }
                "AttendedDays" => settings.attended_days = value.parse().map_err(|_| InvalidSettings)?,
                "PendingDates" => settings.pending_dates = date_list(value)?,
                "DayChanges" => settings.day_changes = day_changes(value)?,
                "AnsweredOff" => settings.answered_off = optional_date(value)?,
                "Overtime" => settings.overtime = optional_overtime(value)?,
                "OvertimeDay" => settings.overtime_day = optional_date(value)?,
                "TodayDate" => settings.today_date = optional_date(value)?,
                "TodayExtra" => settings.today_extra = number(value)?,
                "TodayUnpaidSecs" => settings.today_unpaid_secs = number(value)?,
                "MonthExtra" => settings.month_extra = number(value)?,
                "MonthUnpaidSecs" => settings.month_unpaid_secs = number(value)?,
                "LastOvertimePay" => settings.last_overtime_pay = optional_pay(value),
                "LastRestDayPay" => settings.last_rest_day_pay = optional_pay(value),
                "MiniLeft" => settings.mini_left = number(value)?,
                "MiniTop" => settings.mini_top = number(value)?,
                "PanelLeft" => settings.panel_left = number(value)?,
                "PanelTop" => settings.panel_top = number(value)?,
                "WorkStart" => settings.work_start = duration(&Reader(value).string()?)?,
                "WorkEnd" => settings.work_end = duration(&Reader(value).string()?)?,
                "LunchStart" => settings.lunch_start = duration(&Reader(value).string()?)?,
                "LunchEnd" => settings.lunch_end = duration(&Reader(value).string()?)?,
                "LunchEnabled" => settings.lunch_enabled = boolean(value)?,
                "AlternateWeeks" => settings.alternate_weeks = boolean(value)?,
                "AutoStart" => settings.auto_start = boolean(value)?,
                "Topmost" => settings.topmost = boolean(value)?,
                "IsExpanded" => settings.is_expanded = boolean(value)?,
                "GoalName" => settings.goal_name = Reader(value).string()?,
                "BigWeekAnchor" => settings.big_week_anchor = legacy_date(&Reader(value).string()?)?,
                "WorkDays" => {
                    let mut days = Reader(value);
                    days.require('[')?;
                    settings.work_days = [false; 7];
                    if !days.take(']') {
                        loop {
                            let day: i64 = days.value(0)?.parse().map_err(|_| InvalidSettings)?;
                            if (0..7).contains(&day) {
                                settings.work_days[day as usize] = true;
                            }
                            if days.take(']') {
                                break;
                            }
                            days.require(',')?;
                        }
                    }
                }
                _ => {}
            }
            if reader.take('}') {
                break;
            }
            reader.require(',')?;
        }
    }
    if !reader.0.trim().is_empty() {
        return Err(InvalidSettings);
    }
    if settings.goal_started_at.is_none() || settings.goal_name.is_empty() {
        settings.goal_name.clear();
        settings.goal_amount = 0.0;
        settings.goal_saved = 0.0;
        settings.goal_completed = false;
        settings.goal_started_at = None;
    }
    if !settings.goal_saved.is_finite() || settings.goal_saved < 0.0 {
        settings.goal_saved = 0.0;
    }
    if settings.attendance_month.is_none() {
        settings.attended_days = 0;
    }
    for total in [
        &mut settings.today_extra,
        &mut settings.today_unpaid_secs,
        &mut settings.month_extra,
        &mut settings.month_unpaid_secs,
    ] {
        if !total.is_finite() || *total < 0.0 {
            *total = 0.0;
        }
    }
    Ok(settings)
}

/// Writes the same field names and value formats `parse_settings` reads, so the WPF version can read
/// the file back. Complete records round-trip (NaN positions compare as equal); parsing normalizes
/// incomplete wish/attendance records as described in [`parse_settings`].
pub fn format_settings(settings: &Settings) -> String {
    let s = settings;
    let days = s
        .work_days
        .iter()
        .enumerate()
        .filter(|(_, on)| **on)
        .map(|(day, _)| day.to_string())
        .collect::<Vec<_>>()
        .join(",");
    // shortcut: midnight at a fixed +09:00, so the WPF version reads the same date back only on a +09:00
    // machine; write the local offset if it must work elsewhere.
    let millis = (s.big_week_anchor.to_days() as i128 * 86400 - 9 * 3600) * 1000;
    format!(
        concat!(
            "{{\"MonthlySalary\":{},\"PayDaysPerMonth\":{},\"WorkStart\":\"{}\",\"WorkEnd\":\"{}\",",
            "\"LunchStart\":\"{}\",\"LunchEnd\":\"{}\",\"LunchEnabled\":{},\"WorkDays\":[{}],",
            "\"AlternateWeeks\":{},\"BigWeekAnchor\":\"\\/Date({}+0900)\\/\",\"GoalName\":{},",
            "\"GoalAmount\":{},\"AutoStart\":{},\"Topmost\":{},\"IsExpanded\":{},",
            "\"MiniLeft\":{},\"MiniTop\":{},\"PanelLeft\":{},\"PanelTop\":{},",
            "\"GoalStartedAt\":{},\"GoalSaved\":{},\"GoalCompleted\":{},\"LastOpenDate\":{},",
            "\"AttendanceMonth\":{},\"AttendedDays\":{},\"PendingDates\":[{}],",
            "\"DayChanges\":[{}],\"AnsweredOff\":{},\"Overtime\":{},\"OvertimeDay\":{},",
            "\"TodayDate\":{},\"TodayExtra\":{},\"TodayUnpaidSecs\":{},",
            "\"MonthExtra\":{},\"MonthUnpaidSecs\":{},\"LastOvertimePay\":{},\"LastRestDayPay\":{},\"Calendar\":\"{:?}\",\"Language\":\"{}\"}}"
        ),
        legacy_number(s.monthly_salary),
        legacy_number(s.pay_days_per_month),
        format_duration(s.work_start),
        format_duration(s.work_end),
        format_duration(s.lunch_start),
        format_duration(s.lunch_end),
        s.lunch_enabled,
        days,
        s.alternate_weeks,
        millis,
        quote(&s.goal_name),
        legacy_number(s.goal_amount),
        s.auto_start,
        s.topmost,
        s.is_expanded,
        legacy_number(s.mini_left),
        legacy_number(s.mini_top),
        legacy_number(s.panel_left),
        legacy_number(s.panel_top),
        s.goal_started_at.map_or_else(
            || "null".into(),
            |at| {
                format!(
                    "{{\"Date\":{},\"Secs\":{}}}",
                    format_date(Some(at.date)),
                    legacy_number(at.secs)
                )
            }
        ),
        legacy_number(s.goal_saved),
        s.goal_completed,
        format_date(s.last_open_date),
        format_date(s.attendance_month),
        s.attended_days,
        s.pending_dates
            .iter()
            .map(|date| format_date(Some(*date)))
            .collect::<Vec<_>>()
            .join(","),
        s.day_changes
            .iter()
            .map(|(date, change)| {
                let (kind, pay) = match change.kind {
                    DayChangeKind::Work(pay) => ("Work", Some(pay)),
                    DayChangeKind::Rest => ("Rest", None),
                    DayChangeKind::NoMakeUp => ("NoMakeUp", None),
                    DayChangeKind::OffNow => ("OffNow", None),
                };
                format!(
                    "{{\"Date\":{},\"Kind\":{},\"Pay\":{},\"OffAt\":{}}}",
                    format_date(Some(*date)),
                    quote(kind),
                    format_pay(pay),
                    change.off_at.map_or_else(|| "null".into(), |secs| secs.to_string())
                )
            })
            .collect::<Vec<_>>()
            .join(","),
        format_date(s.answered_off),
        s.overtime.map_or_else(
            || "null".into(),
            |segment| format!(
                "{{\"Date\":{},\"Start\":{},\"Pay\":{}}}",
                format_date(Some(segment.date)),
                legacy_number(segment.start),
                format_pay(Some(segment.pay))
            )
        ),
        format_date(s.overtime_day),
        format_date(s.today_date),
        legacy_number(s.today_extra),
        legacy_number(s.today_unpaid_secs),
        legacy_number(s.month_extra),
        legacy_number(s.month_unpaid_secs),
        format_pay(s.last_overtime_pay),
        format_pay(s.last_rest_day_pay),
        s.calendar,
        s.language.code(),
    )
}

fn optional_pay(value: &str) -> Option<Pay> {
    if Reader(value).string().ok().as_deref() == Some("unpaid") {
        return Some(Pay::Unpaid);
    }
    match number(value).ok()? {
        1.0 => Some(Pay::X1),
        1.25 => Some(Pay::X1_25),
        1.35 => Some(Pay::X1_35),
        1.5 => Some(Pay::X1_5),
        2.0 => Some(Pay::X2),
        3.0 => Some(Pay::X3),
        _ => None,
    }
}

fn format_pay(pay: Option<Pay>) -> String {
    match pay {
        None => "null".into(),
        Some(Pay::Unpaid) => quote("unpaid"),
        Some(pay) => pay.multiplier().to_string(),
    }
}

fn day_changes(value: &str) -> Result<std::collections::BTreeMap<Date, DayChange>, InvalidSettings> {
    let mut reader = Reader(value);
    let mut changes = std::collections::BTreeMap::new();
    reader.require('[')?;
    if !reader.take(']') {
        loop {
            let (mut date, mut kind, mut pay, mut off_at) = (None, None, None, None);
            object(reader.value(0)?, |key, value| {
                match key {
                    "Date" => date = optional_date(value)?,
                    "Kind" => kind = Some(Reader(value).string()?),
                    "Pay" => pay = optional_pay(value),
                    "OffAt" if value != "null" => {
                        let secs = value.parse::<i32>().map_err(|_| InvalidSettings)?;
                        if !(0..=86400).contains(&secs) {
                            return Err(InvalidSettings);
                        }
                        off_at = Some(secs);
                    }
                    _ => {}
                }
                Ok(())
            })?;
            let date = date.ok_or(InvalidSettings)?;
            let kind = match kind.as_deref().ok_or(InvalidSettings)? {
                "Work" => pay.map(DayChangeKind::Work),
                "Rest" => Some(DayChangeKind::Rest),
                "NoMakeUp" => Some(DayChangeKind::NoMakeUp),
                "OffNow" if off_at.is_some() => Some(DayChangeKind::OffNow),
                _ => return Err(InvalidSettings),
            };
            // shortcut: a Work entry without valid pay is dropped; add an unset-pay state if needed.
            changes.remove(&date);
            if let Some(kind) = kind {
                changes.insert(date, DayChange { kind, off_at });
            }
            if reader.take(']') {
                break;
            }
            reader.require(',')?;
        }
    }
    Ok(changes)
}

fn optional_overtime(value: &str) -> Result<Option<Overtime>, InvalidSettings> {
    if value == "null" {
        return Ok(None);
    }
    let (mut date, mut start, mut pay) = (None, None, None);
    object(value, |key, value| {
        match key {
            "Date" => date = optional_date(value)?,
            "Start" => start = Some(number(value)?),
            "Pay" => pay = optional_pay(value),
            _ => {}
        }
        Ok(())
    })?;
    let date = date.ok_or(InvalidSettings)?;
    let start = start.ok_or(InvalidSettings)?;
    if !start.is_finite() || !(0.0..86400.0).contains(&start) {
        return Err(InvalidSettings);
    }
    // shortcut: an overtime segment without valid pay is dropped; add an unset-pay state if needed.
    Ok(pay.map(|pay| Overtime { date, start, pay }))
}

fn format_date(date: Option<Date>) -> String {
    date.map_or_else(
        || "null".into(),
        |date| quote(&format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)),
    )
}

fn optional_date(value: &str) -> Result<Option<Date>, InvalidSettings> {
    if value == "null" {
        return Ok(None);
    }
    let date = iso_date(&Reader(value).string()?)?;
    if !(1..=9999).contains(&date.year) {
        return Err(InvalidSettings);
    }
    Ok(Some(date))
}

fn optional_instant(value: &str) -> Result<Option<DateTime>, InvalidSettings> {
    if value == "null" {
        return Ok(None);
    }
    let (mut date, mut secs) = (None, None);
    object(value, |key, value| {
        match key {
            "Date" => date = optional_date(value)?,
            "Secs" => secs = Some(number(value)?),
            _ => {}
        }
        Ok(())
    })?;
    let at = DateTime {
        date: date.ok_or(InvalidSettings)?,
        secs: secs.ok_or(InvalidSettings)?,
    };
    if !at.secs.is_finite() || !(0.0..86400.0).contains(&at.secs) {
        return Err(InvalidSettings);
    }
    Ok(Some(at))
}

fn date_list(value: &str) -> Result<Vec<Date>, InvalidSettings> {
    let mut reader = Reader(value);
    let mut dates = Vec::new();
    reader.require('[')?;
    if !reader.take(']') {
        loop {
            dates.push(optional_date(reader.value(0)?)?.ok_or(InvalidSettings)?);
            if reader.take(']') {
                break;
            }
            reader.require(',')?;
        }
    }
    dates.sort_unstable();
    dates.dedup();
    Ok(dates)
}

/// `%APPDATA%\NiuMaEncourager`.
pub fn settings_dir() -> io::Result<PathBuf> {
    data_dir(ID)
}

/// True when `dir` holds no `settings.json` at all: the first run, which gets the guide. A legacy file
/// or one that cannot be parsed is not a first run. Ask before [`load_settings`], which moves a bad file away.
pub fn first_run(dir: &Path) -> bool {
    !dir.join("settings.json").exists()
}

/// Windows display language, used only when starting without a settings file.
pub fn display_language() -> Language {
    // SAFETY: This query has no parameters or side effects.
    Language::from_windows_ui_language(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}

/// Reads `settings.json` in `dir`. Missing file → defaults. Unparsable file → it is moved to
/// `settings.json.bak` (replacing an older backup) and defaults are returned. Never fails.
pub fn load_settings(dir: &Path) -> Settings {
    read(dir, "settings", |text| parse_settings(text).ok()).unwrap_or_default()
}

/// Writes `settings.json` in `dir` atomically: a temporary file in the same directory, flushed, then
/// renamed over the target. Creates `dir` if needed. Leaves no temporary file behind on failure.
pub fn save_settings(dir: &Path, settings: &Settings) -> io::Result<()> {
    write_atomic(dir, "settings", &format_settings(settings))
}

// ---------- public holidays ----------

/// Parses holiday data: `{"days":[{"name":"元旦","date":"2027-01-01","isOffDay":true}, …]}`, the format of
/// one year file of github.com/NateScarlet/holiday-cn. `isOffDay` true is a holiday and needs a name;
/// false is a make-up workday. Other fields are ignored. `None` when anything is wrong.
pub fn parse_holidays(json: &str) -> Option<Holidays> {
    let mut holidays = Holidays::default();
    object(json.trim_start_matches('\u{feff}'), |key, value| {
        if key != "days" {
            return Ok(());
        }
        let mut days = Reader(value);
        days.require('[')?;
        if days.take(']') {
            return Ok(());
        }
        loop {
            let (mut name, mut date, mut off) = (None, None, None);
            object(days.value(0)?, |key, value| {
                match key {
                    "name" => name = Some(Reader(value).string()?),
                    "date" => date = Some(iso_date(&Reader(value).string()?)?),
                    "isOffDay" => off = Some(boolean(value)?),
                    _ => {}
                }
                Ok(())
            })?;
            let holiday = match (off.ok_or(InvalidSettings)?, name) {
                (false, _) => None,
                (true, Some(name)) if !name.trim().is_empty() => Some(name),
                _ => return Err(InvalidSettings),
            };
            holidays.set(date.ok_or(InvalidSettings)?, holiday);
            if days.take(']') {
                return Ok(());
            }
            days.require(',')?;
        }
    })
    .ok()?;
    Some(holidays)
}

/// What the updater accepts as the arrangement of `year`: data that parses, holds a holiday in that
/// year and no date outside it and the year before (a notice can open with the last days of December).
pub fn parse_year(json: &str, year: i32) -> Option<Holidays> {
    let holidays = parse_holidays(json)?;
    let fits = holidays
        .days()
        .all(|(date, _)| date.year == year || date.year == year - 1)
        && holidays.days().any(|(date, name)| date.year == year && name.is_some());
    fits.then_some(holidays)
}

/// Validates a holidays-jp date-to-name object and converts it through the shared holiday parser.
pub fn parse_jp_year(json: &str, year: i32) -> Option<Holidays> {
    let mut days = Vec::new();
    object(json, |key, value| {
        let date = iso_date(key)?;
        let name = Reader(value).string()?;
        if date.year != year || name.trim().is_empty() {
            return Err(InvalidSettings);
        }
        days.push(format!(
            "{{\"name\":{},\"date\":{},\"isOffDay\":true}}",
            quote(&name),
            quote(key)
        ));
        Ok(())
    })
    .ok()?;
    let holidays = parse_holidays(&format!("{{\"days\":[{}]}}", days.join(",")))?;
    (holidays.days().count() >= 10).then_some(holidays)
}

/// The text [`parse_holidays`] reads back, one day per line.
pub fn format_holidays(holidays: &Holidays) -> String {
    let days: Vec<String> = holidays
        .days()
        .map(|(date, name)| {
            let named = name.map_or(String::new(), |name| format!("\"name\":{},", quote(name)));
            format!(
                "{{{named}\"date\":\"{:04}-{:02}-{:02}\",\"isOffDay\":{}}}",
                date.year,
                date.month,
                date.day,
                name.is_some()
            )
        })
        .collect();
    format!("{{\"days\":[\n{}\n]}}\n", days.join(",\n"))
}

/// The years built into the program: 2026 and 2027, for the selected country only.
pub fn builtin_holidays(calendar: Calendar) -> Holidays {
    let json = match calendar {
        Calendar::CN => include_str!("../assets/holidays.json"),
        Calendar::JP => include_str!("../assets/holidays-jp.json"),
        Calendar::None => return Holidays::default(),
    };
    parse_holidays(json).unwrap_or_default()
}

/// The country-specific file stem, or no file when calendars are disabled.
pub fn holiday_file(calendar: Calendar) -> Option<&'static str> {
    match calendar {
        Calendar::CN => Some("holidays"),
        Calendar::JP => Some("holidays-jp"),
        Calendar::None => None,
    }
}

/// Built-in data with the selected country's local file laid over it. Broken files change nothing.
pub fn load_holidays(dir: &Path, calendar: Calendar) -> Holidays {
    let mut holidays = builtin_holidays(calendar);
    if let Some(file) = holiday_file(calendar).and_then(|name| read(dir, name, parse_holidays)) {
        holidays.extend(file);
    }
    holidays
}

/// Writes the selected country's local file atomically, like [`save_settings`].
pub fn save_holidays(dir: &Path, calendar: Calendar, holidays: &Holidays) -> io::Result<()> {
    let name =
        holiday_file(calendar).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no calendar selected"))?;
    write_atomic(dir, name, &format_holidays(holidays))
}

// ---------- holiday updater ----------

/// The running holiday updater. `std::process::Command` would start it too, at about 40 KB of executable.
pub struct Updater(HANDLE);

impl Updater {
    /// Starts `niuma-holidays.exe` from beside this executable, without waiting for it.
    pub fn start(country: &str) -> io::Result<Updater> {
        let exe = std::env::current_exe()?.with_file_name("niuma-holidays.exe");
        let mut command = vec![u16::from(b'"')];
        command.extend(exe.as_os_str().encode_wide());
        command.extend(format!("\" {country}").encode_utf16());
        Updater::run(command)
    }

    fn run(mut command: Vec<u16>) -> io::Result<Updater> {
        command.push(0);
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the command line is a writable null-terminated buffer, and both structs outlive the call.
        // The thread handle is this function's to close.
        unsafe {
            CreateProcessW(
                None,
                Some(PWSTR(command.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                None,
                &startup,
                &mut process,
            )?;
            let _ = CloseHandle(process.hThread);
        }
        Ok(Updater(process.hProcess))
    }

    /// Whether it ended with exit code 0, or `None` while it runs.
    pub fn finished(&self) -> Option<bool> {
        let mut code = 0;
        // SAFETY: the process handle is this struct's own and open until it is dropped.
        let known = unsafe { GetExitCodeProcess(self.0, &mut code) }.is_ok();
        (!known || code != STILL_ACTIVE.0 as u32).then_some(known && code == 0)
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        // SAFETY: the one handle kept from CreateProcessW.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// ---------- packed form ----------

/// Removes what the first run of a packed program leaves: its stub (bootstrap/) restores this program
/// in its own place and stays behind as `<program>.old`. The stub may still be exiting, so a refusal
/// is retried for a second.
pub fn remove_stub() {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut stub = program.into_os_string();
    stub.push(".old");
    for _ in 0..20 {
        if !matches!(std::fs::remove_file(&stub), Err(error) if error.kind() == io::ErrorKind::PermissionDenied) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

// ---------- auto-start ----------

/// Reads the Run-key value for this application and compares it with the running executable.
pub fn autostart_enabled() -> bool {
    kit::platform::autostart_enabled(ID)
}

/// Writes or deletes that value. Deleting a value that is not there is success.
pub fn set_autostart(enabled: bool) -> io::Result<()> {
    kit::platform::set_autostart(ID, enabled)
}

// ---------- screen placement ----------

/// Restores the full-height content box's top-left, without its shadow, keeping the visible view's
/// saved bottom edge. WPF saved only `mini_*`, as the active 360×192 or 360×510 window's top-left;
/// Rust's `Widget::moved` writes both pairs with the current view dimensions.
pub fn restore_position(settings: &Settings, areas: &[Area], primary: usize) -> (f64, f64) {
    let height = if settings.is_expanded {
        PANEL_HEIGHT
    } else {
        MINI_HEIGHT
    };
    let (left, top) = if settings.panel_left.is_finite() && settings.panel_top.is_finite() {
        if settings.is_expanded {
            (settings.panel_left, settings.panel_top)
        } else {
            (settings.mini_left, settings.mini_top)
        }
    } else {
        let wpf_height = if settings.is_expanded { 510.0 } else { 192.0 };
        (settings.mini_left, settings.mini_top + (wpf_height - f64::from(height)))
    };
    let (left, top) = ensure_on_screen(left, top, WIDTH.into(), height.into(), areas, primary);
    (left, top - f64::from(PANEL_HEIGHT - height))
}

// ---------- tray icon ----------

/// The notification-area icon. Dropping it removes the icon.
pub struct Tray(kit::platform::Tray);

impl Tray {
    /// Adds the icon. Icon events arrive at `hwnd` as the window message `message`.
    pub fn new(hwnd: HWND, message: u32) -> windows::core::Result<Tray> {
        kit::platform::Tray::new(
            hwnd,
            message,
            include_bytes!("../assets/app-icon.png"),
            Language::Zh.text("app.name"),
        )
        .map(Tray)
    }

    /// A left click shows the widget; a right click shows the application's four commands.
    pub fn on_message(&self, lparam: LPARAM, auto_start: bool) -> Option<TrayCommand> {
        use kit::platform::{MenuItem, TrayEvent};
        let items = [
            MenuItem {
                id: 1,
                label: Language::Zh.text("tray.show"),
                checked: false,
                separator_before: false,
            },
            MenuItem {
                id: 2,
                label: Language::Zh.text("set.autostart"),
                checked: auto_start,
                separator_before: false,
            },
            MenuItem {
                id: 4,
                label: Language::Zh.text("tray.update"),
                checked: false,
                separator_before: false,
            },
            MenuItem {
                id: 3,
                label: Language::Zh.text("tray.quit"),
                checked: false,
                separator_before: true,
            },
        ];
        match self.0.on_message(lparam, &items)? {
            TrayEvent::Click | TrayEvent::Command(1) => Some(TrayCommand::Show),
            TrayEvent::Command(2) => Some(TrayCommand::ToggleAutoStart),
            TrayEvent::Command(3) => Some(TrayCommand::Exit),
            TrayEvent::Command(4) => Some(TrayCommand::UpdateHolidays),
            _ => None,
        }
    }
}

// ---------- single instance ----------

/// Held for the life of the process by the one running instance.
pub struct SingleInstance {
    _inner: kit::platform::SingleInstance,
}

impl SingleInstance {
    /// `Some` for the first instance. An existing instance is asked to show its window.
    pub fn acquire() -> Option<SingleInstance> {
        kit::platform::SingleInstance::acquire(ID, &instance_suffix()).map(|inner| SingleInstance { _inner: inner })
    }
}

/// The registered window message a second instance broadcasts to show the widget.
pub fn show_message() -> u32 {
    kit::platform::show_message(ID, &instance_suffix())
}

fn instance_suffix() -> String {
    std::env::var("NIUMA_INSTANCE").unwrap_or_default()
}

fn boolean(value: &str) -> Result<bool, InvalidSettings> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(InvalidSettings),
    }
}

fn number(value: &str) -> Result<f64, InvalidSettings> {
    Reader(value).number()
}

fn legacy_number(value: f64) -> String {
    if value == f64::INFINITY {
        "INF".into()
    } else if value == f64::NEG_INFINITY {
        "-INF".into()
    } else {
        value.to_string()
    }
}

fn duration(text: &str) -> Result<i32, InvalidSettings> {
    // shortcut: whole-second durations match Settings, add fractions when its time fields support them.
    let negative = text.starts_with('-');
    let mut rest = text
        .strip_prefix('-')
        .unwrap_or(text)
        .strip_prefix('P')
        .ok_or(InvalidSettings)?;
    let mut seconds = 0i64;
    let mut count = 0;
    if let Some((days, tail)) = rest.split_once('D') {
        if days.is_empty() || !days.bytes().all(|c| c.is_ascii_digit()) {
            return Err(InvalidSettings);
        }
        seconds = days
            .parse::<i64>()
            .ok()
            .and_then(|days| days.checked_mul(86400))
            .ok_or(InvalidSettings)?;
        count += 1;
        rest = tail;
    }
    if !rest.is_empty() {
        rest = rest.strip_prefix('T').ok_or(InvalidSettings)?;
        if rest.is_empty() {
            return Err(InvalidSettings);
        }
        for (unit, factor) in [('H', 3600), ('M', 60), ('S', 1)] {
            if let Some((part, tail)) = rest.split_once(unit) {
                if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
                    return Err(InvalidSettings);
                }
                seconds = part
                    .parse::<i64>()
                    .ok()
                    .and_then(|v| v.checked_mul(factor))
                    .and_then(|v| seconds.checked_add(v))
                    .ok_or(InvalidSettings)?;
                count += 1;
                rest = tail;
            }
        }
    }
    if count == 0 || !rest.is_empty() {
        return Err(InvalidSettings);
    }
    i32::try_from(if negative { -seconds } else { seconds }).map_err(|_| InvalidSettings)
}

fn format_duration(seconds: i32) -> String {
    let mut text = if seconds < 0 { "-PT" } else { "PT" }.to_string();
    let value = (seconds as i64).abs();
    if value / 3600 != 0 {
        text.push_str(&format!("{}H", value / 3600));
    }
    if value / 60 % 60 != 0 {
        text.push_str(&format!("{}M", value / 60 % 60));
    }
    if value % 60 != 0 || value == 0 {
        text.push_str(&format!("{}S", value % 60));
    }
    text
}

/// `YYYY-MM-DD`, a date that exists.
fn iso_date(text: &str) -> Result<Date, InvalidSettings> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(InvalidSettings);
    }
    let digits = |range: std::ops::Range<usize>| {
        text.get(range)
            .filter(|part| part.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|part| part.parse::<i32>().ok())
            .ok_or(InvalidSettings)
    };
    let date = Date::new(digits(0..4)?, digits(5..7)? as u8, digits(8..10)? as u8);
    if Date::from_days(date.to_days()) != date {
        return Err(InvalidSettings);
    }
    Ok(date)
}

/// Walks one JSON object: `field(key, raw value)` for each member. Nothing may follow the object.
fn object<'a>(
    text: &'a str,
    mut field: impl FnMut(&str, &'a str) -> Result<(), InvalidSettings>,
) -> Result<(), InvalidSettings> {
    let mut reader = Reader(text);
    reader.require('{')?;
    if !reader.take('}') {
        loop {
            let key = reader.string()?;
            reader.require(':')?;
            field(&key, reader.value(0)?)?;
            if reader.take('}') {
                break;
            }
            reader.require(',')?;
        }
    }
    if reader.0.trim().is_empty() {
        Ok(())
    } else {
        Err(InvalidSettings)
    }
}

fn legacy_date(text: &str) -> Result<Date, InvalidSettings> {
    let text = text
        .strip_prefix("/Date(")
        .and_then(|s| s.strip_suffix(")/"))
        .ok_or(InvalidSettings)?;
    let split = text
        .char_indices()
        .find(|(i, c)| *i > 0 && (*c == '+' || *c == '-'))
        .map(|(i, _)| i);
    let (stamp, offset) = split.map_or((text, ""), |i| text.split_at(i));
    let offset_minutes = if offset.is_empty() {
        0
    } else {
        if offset.len() != 5 || !offset.as_bytes()[1..].iter().all(u8::is_ascii_digit) {
            return Err(InvalidSettings);
        }
        let hours: i128 = offset[1..3].parse().map_err(|_| InvalidSettings)?;
        let minutes: i128 = offset[3..].parse().map_err(|_| InvalidSettings)?;
        if hours > 23 || minutes > 59 {
            return Err(InvalidSettings);
        }
        (hours * 60 + minutes) * if offset.starts_with('-') { -1 } else { 1 }
    };
    let millis: i128 = stamp.parse().map_err(|_| InvalidSettings)?;
    let local = millis.checked_add(offset_minutes * 60000).ok_or(InvalidSettings)?;
    let days = local.div_euclid(86400000);
    if days < Date::new(i32::MIN, 1, 1).to_days() as i128 || days > Date::new(i32::MAX, 12, 31).to_days() as i128 {
        return Err(InvalidSettings);
    }
    Ok(Date::from_days(days as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_reports_how_its_process_ended() {
        for (code, updated) in [(0, true), (3, false)] {
            let updater = Updater::run(format!("cmd /c exit {code}").encode_utf16().collect()).unwrap();
            let ended = std::iter::repeat_with(|| {
                std::thread::sleep(std::time::Duration::from_millis(20));
                updater.finished()
            })
            .take(500)
            .flatten()
            .next();
            assert_eq!(ended, Some(updated));
        }
        assert!(Updater::run("no-such-program-niuma".encode_utf16().collect()).is_err());
    }

    #[test]
    fn languages_parse_round_trip_and_old_settings_stay_chinese() {
        assert_eq!(Settings::default().language, Language::Zh);
        assert_eq!(parse_settings("{}").unwrap().language, Language::Zh);
        for (language, code) in [(Language::Zh, "zh"), (Language::Ja, "ja"), (Language::En, "en")] {
            let settings = Settings {
                language,
                ..Settings::default()
            };
            let text = format_settings(&settings);
            assert!(text.contains(&format!("\"Language\":\"{code}\"")));
            assert_eq!(parse_settings(&text).unwrap().language, language);
        }
        for value in ["\"ZH\"", "\"fr\"", "null", "0"] {
            assert!(parse_settings(&format!("{{\"Language\":{value}}}")).is_err());
        }
    }

    #[test]
    fn escaped_strings_unknown_fields_and_extreme_values_round_trip() {
        let settings = Settings {
            goal_name: "\"\\/\n\t\0相机📷".into(),
            goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
            work_start: i32::MIN,
            work_end: i32::MAX,
            lunch_start: 0,
            lunch_end: -1,
            monthly_salary: f64::INFINITY,
            goal_amount: f64::NEG_INFINITY,
            big_week_anchor: Date::new(1969, 12, 31),
            ..Settings::default()
        };
        let parsed = parse_settings(&format_settings(&settings)).unwrap();
        assert_eq!(parsed.goal_name, settings.goal_name);
        assert_eq!(parsed.work_start, i32::MIN);
        assert_eq!(parsed.work_end, i32::MAX);
        assert_eq!(parsed.lunch_start, 0);
        assert_eq!(parsed.lunch_end, -1);
        assert_eq!(parsed.monthly_salary, f64::INFINITY);
        assert_eq!(parsed.goal_amount, f64::NEG_INFINITY);
        assert_eq!(parsed.big_week_anchor, settings.big_week_anchor);
        let parsed = parse_settings(
            r#"{"Unknown":{"list":[null,true,"x",{}]},"GoalName":"\uD83D\uDCF7","GoalStartedAt":{"Date":"2026-11-10","Secs":0},"WorkStart":"P1DT2H3M4S"}"#,
        )
        .unwrap();
        assert_eq!(parsed.goal_name, "📷");
        assert_eq!(parsed.work_start, 93784);
    }

    #[test]
    fn malformed_values_fail_without_panicking() {
        for text in [
            "[]",
            "{} trailing",
            "{,}",
            r#"{"GoalName":"\uD800"}"#,
            r#"{"GoalName":"\uDC00"}"#,
            r#"{"GoalName":"\uXYZ0"}"#,
            r#"{"WorkStart":"PT999999999999999999999H"}"#,
            r#"{"WorkStart":"PT"}"#,
            r#"{"WorkDays":[1,]}"#,
            r#"{"MonthlySalary":01}"#,
            r#"{"AutoStart":1}"#,
            r#"{"BigWeekAnchor":"/Date(170141183460469231731687303715884105727+0900)/"}"#,
            r#"{"BigWeekAnchor":"/Date(0+09xx)/"}"#,
        ] {
            assert!(parse_settings(text).is_err(), "{text}");
        }
        let text = format!("{{\"Unknown\":{}0{}}}", "[".repeat(40), "]".repeat(40));
        assert!(parse_settings(&text).is_err());
        assert_eq!(ensure_on_screen(f64::NAN, 0.0, 1.0, 1.0, &[], usize::MAX), (0.0, 0.0));
    }
}
