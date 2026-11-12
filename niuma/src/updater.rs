//! The holiday updater (ticket 25): downloads this year's and next year's arrangement and writes
//! the selected country's file in `%APPDATA%\NiuMaEncourager`, laid over its built-in years.
//! The widget starts it and rereads the file when it has exited; exit code 0 means the file is new.
//! It sends nothing but the two requests.
#![windows_subsystem = "windows"]

use niuma::platform;
use niuma::salary::{Calendar, Holidays};
use std::path::Path;
use std::process::ExitCode;
use std::{fs, io};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::HSTRING;

/// One year from holiday-cn or holidays-jp, for the selected country.
// shortcut: one source and the system's download cache, add a second URL when this one stops answering.
fn url(calendar: Calendar, year: i32) -> String {
    match calendar {
        Calendar::CN => format!("https://cdn.jsdelivr.net/gh/NateScarlet/holiday-cn@master/{year}.json"),
        Calendar::JP => format!("https://holidays-jp.github.io/api/v1/{year}/date.json"),
        Calendar::None => unreachable!("the updater only accepts CN or JP"),
    }
}

fn download(dir: &Path, calendar: Calendar, year: i32) -> io::Result<String> {
    let path = dir.join(format!("holidays.{}.download", std::process::id()));
    // SAFETY: both strings are null-terminated and live through this blocking call.
    let done = unsafe {
        URLDownloadToFileW(
            None,
            &HSTRING::from(url(calendar, year)),
            &HSTRING::from(path.as_os_str()),
            0,
            None,
        )
    };
    let text = done.map_err(io::Error::other).and_then(|()| fs::read_to_string(&path));
    let _ = fs::remove_file(&path);
    text
}

fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let calendar = match args.next() {
        None => Calendar::CN,
        Some(arg) if arg == "CN" => Calendar::CN,
        Some(arg) if arg == "JP" => Calendar::JP,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected CN or JP")),
    };
    if args.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected one country argument",
        ));
    }
    let name = platform::holiday_file(calendar)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no calendar selected"))?;
    let dir = platform::settings_dir()?;
    fs::create_dir_all(&dir)?;
    // SAFETY: GetLocalTime only fills the struct it returns.
    let year = i32::from(unsafe { GetLocalTime() }.wYear);
    // Keep what a valid file already holds: other years, and days written by hand.
    let mut holidays: Holidays = fs::read_to_string(dir.join(format!("{name}.json")))
        .ok()
        .and_then(|text| platform::parse_holidays(&text))
        .unwrap_or_default();
    // Next year's notice may not be out yet: only this year has to be there.
    for (year, required) in [(year, true), (year + 1, false)] {
        match download(&dir, calendar, year) {
            Ok(text) => holidays.extend(
                match calendar {
                    Calendar::CN => platform::parse_year(&text, year),
                    Calendar::JP => platform::parse_jp_year(&text, year),
                    Calendar::None => None,
                }
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a holiday arrangement"))?,
            ),
            Err(error) if required => return Err(error),
            Err(_) => {}
        }
    }
    platform::save_holidays(&dir, calendar, &holidays)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
