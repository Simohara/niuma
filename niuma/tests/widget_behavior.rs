//! Ticket 05: widget-model behaviour without a window — the five states, the money settle and odometer,
//! the coin flash, the wish, and settings validation. Only the public interface is used; time is injected.
//!
//! Sources: `proto:N` = line N of `spike/proto-morph/index.html`; `spec` = `docs/规格-Rust重写.md`.
//!
//! Test settings (`base`): 207360 / 24 pay days = 8640 a day; 09:00–18:00 minus lunch 12:00–13:00 = 8 h,
//! so 1080 an hour and exactly 0.3 a second. 2026-11-10 is a Tuesday; Nov 2–6 and Nov 9 are its six past
//! workdays, so the month total is 6 × 8640 = 51840 plus today.
//!
//! Instants are chosen so no shown amount sits on a digit boundary, except where noted, and amounts are
//! compared with a tolerance of one last-digit step so rounding and truncation both pass.

// Test helpers may unwrap: a failure here is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use niuma::salary::{Date, DateTime, Settings, hm};
use niuma::scene::{Color, Field, Font, Icon, Id, Kind, Rect, Scene, TextMeasure, Toggle};
use niuma::widget::{Key, Now, Pointer, View, Widget, WindowOp};

// ---------- harness ----------

/// Deterministic stand-in for DirectWrite: every character is half an em wide (tabular by construction).
struct FakeMeasure;

impl TextMeasure for FakeMeasure {
    fn width(&self, text: &str, _font: Font, size: f32, _weight: u16) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

const TUESDAY: Date = Date::new(2026, 11, 10);
const SATURDAY: Date = Date::new(2026, 11, 14);
/// 6 past workdays × 8640.
const MONTH_BASE: f64 = 51840.0;
/// Frames per second for dense sampling.
const FPS: f64 = 240.0;

fn hms(h: u32, m: u32, s: f64) -> f64 {
    (h * 3600 + m * 60) as f64 + s
}

/// Wall clock and animation clock advance together: mono is the seconds since midnight.
fn at(secs: f64) -> Now {
    at_on(TUESDAY, secs)
}

fn at_on(date: Date, secs: f64) -> Now {
    Now {
        wall: DateTime { date, secs },
        mono: secs,
    }
}

fn base(expanded: bool) -> Settings {
    Settings {
        goal_name: "一件冲锋衣".into(),
        goal_amount: 2500.0,
        goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
        // Already settled for the Tuesday the tests run on, so the first tick saves nothing.
        last_open_date: Some(TUESDAY),
        attendance_month: Some(Date::new(2026, 11, 1)),
        attended_days: 6,
        monthly_salary: 207360.0,
        pay_days_per_month: 24.0,
        work_start: hm(9, 0),
        work_end: hm(18, 0),
        lunch_start: hm(12, 0),
        lunch_end: hm(13, 0),
        is_expanded: expanded,
        // Concrete positions instead of NaN, so saved settings compare equal.
        mini_left: 100.0,
        mini_top: 404.0,
        panel_left: 100.0,
        panel_top: 100.0,
        ..Settings::default()
    }
}

fn start(settings: Settings, now: Now) -> Widget {
    let mut w = Widget::new(settings, Box::new(FakeMeasure), now);
    w.tick(now);
    w.take_ops();
    w
}

/// Like the Shell: tick, then read the frame.
fn frame(w: &mut Widget, now: Now) -> Scene {
    w.tick(now);
    w.scene(now)
}

/// `n` frames at `FPS` starting at `from` (seconds since midnight on the Tuesday).
fn frames(w: &mut Widget, from: f64, n: usize) -> Vec<Scene> {
    (0..n).map(|i| frame(w, at(from + i as f64 / FPS))).collect()
}

fn click(w: &mut Widget, id: Id, now: Now) {
    let r = frame(w, now)
        .rect(id)
        .unwrap_or_else(|| panic!("{id:?} is not in the scene"));
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    w.pointer(Pointer::Down, x, y, now);
    w.pointer(Pointer::Up, x, y, now);
}

/// Opens the settings page at `now` and returns an instant after its 0.5 s transition (proto:257).
fn open_settings(w: &mut Widget, now: Now) -> Now {
    click(w, Id::Gear, now);
    let later = at_on(now.wall.date, now.wall.secs + 0.6);
    w.tick(later);
    assert_eq!(w.view(), View::Settings);
    later
}

/// Click the field, select all, then type `input` (or delete everything when it is empty).
fn type_into(w: &mut Widget, field: Field, input: &str, now: Now) {
    click(w, Id::Field(field), now);
    w.key(Key::SelectAll, now);
    if input.is_empty() {
        w.key(Key::Backspace, now);
    } else {
        w.text(input, now);
    }
}

fn saved(ops: &[WindowOp]) -> Option<&Settings> {
    ops.iter().rev().find_map(|op| match op {
        WindowOp::SaveSettings(s) => Some(s),
        _ => None,
    })
}

fn alpha(kind: &Kind) -> Option<f32> {
    match kind {
        Kind::Fill { color, .. } | Kind::Border { color, .. } | Kind::Text { color, .. } | Kind::Icon { color, .. } => {
            Some(color.a)
        }
        Kind::Image { .. } => Some(1.0),
        Kind::PushClip { .. } | Kind::PopClip => None,
    }
}

/// Something of this element is actually painted.
fn visible(scene: &Scene, id: Id) -> bool {
    scene.find(id).any(|item| alpha(&item.kind).is_some_and(|a| a > 0.01))
}

fn texts(scene: &Scene, id: Id) -> Vec<String> {
    scene
        .find(id)
        .filter_map(|item| match &item.kind {
            Kind::Text { text, color, .. } if color.a > 0.01 => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn text(scene: &Scene, id: Id) -> String {
    texts(scene, id)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{id:?} has no text"))
}

fn text_color(scene: &Scene, id: Id) -> Color {
    scene
        .find(id)
        .find_map(|item| match &item.kind {
            Kind::Text { color, .. } => Some(*color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{id:?} has no text"))
}

fn fill(scene: &Scene, id: Id) -> Color {
    scene
        .find(id)
        .find_map(|item| match &item.kind {
            Kind::Fill { color, .. } => Some(*color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{id:?} has no fill"))
}

fn icon(scene: &Scene, id: Id) -> Icon {
    scene
        .find(id)
        .find_map(|item| match &item.kind {
            Kind::Icon { icon, .. } => Some(*icon),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{id:?} has no icon"))
}

fn assert_color(got: Color, want: Color, what: &str) {
    let close = |a: f32, b: f32| (a - b).abs() < 0.002;
    assert!(
        close(got.r, want.r) && close(got.g, want.g) && close(got.b, want.b) && close(got.a, want.a),
        "{what}: got {got:?}, want {want:?}"
    );
}

fn assert_near(got: f64, want: f64, tol: f64, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: got {got}, want {want} ± {tol}");
}

fn power1_out(x: f64) -> f64 {
    1.0 - (1.0 - x).powi(2)
}

fn power2_out(x: f64) -> f64 {
    1.0 - (1.0 - x).powi(3)
}

/// One odometer digit cell: its clip and the digits painted inside it, top to bottom.
struct Cell {
    clip: Rect,
    digits: Vec<(char, f32)>,
}

/// Digit cells of an amount element (see `Id::AmountInt`): innermost clips holding single-digit texts,
/// left to right. Texts outside a cell (the "¥", the ".") are skipped.
fn cells(scene: &Scene, id: Id) -> Vec<Cell> {
    let (mut open, mut done) = (Vec::<Cell>::new(), Vec::new());
    for item in scene.find(id) {
        match &item.kind {
            Kind::PushClip { rect, .. } => open.push(Cell {
                clip: *rect,
                digits: Vec::new(),
            }),
            Kind::PopClip => {
                if let Some(mut cell) = open.pop().filter(|c| !c.digits.is_empty()) {
                    cell.digits.sort_by(|a, b| a.1.total_cmp(&b.1));
                    done.push(cell);
                }
            }
            Kind::Text { text, y, color, .. } if color.a > 0.01 => {
                let mut chars = text.chars();
                if let (Some(cell), Some(d), None) = (open.last_mut(), chars.next(), chars.next())
                    && d.is_ascii_digit()
                {
                    cell.digits.push((d, *y));
                }
            }
            _ => {}
        }
    }
    done
}

/// The digits of cells that are all at rest (one digit each).
fn digits(cells: &[Cell], what: &str) -> String {
    cells
        .iter()
        .map(|c| match c.digits.as_slice() {
            [(d, _)] => *d,
            other => panic!("{what}: a cell shows {} digits, expected one", other.len()),
        })
        .collect()
}

/// Today's amount as shown, all cells at rest.
fn amount(scene: &Scene) -> f64 {
    let int = digits(&cells(scene, Id::AmountInt), "AmountInt");
    let dec = digits(&cells(scene, Id::AmountDec), "AmountDec");
    assert_eq!(dec.len(), 4, "four decimals (proto:310)");
    format!("{int}.{dec}").parse().unwrap()
}

/// Month total as shown, all cells at rest; two decimals (proto:311).
fn month(scene: &Scene) -> f64 {
    let all = digits(&cells(scene, Id::MonthTotal), "MonthTotal");
    assert!(all.len() > 2);
    format!("{}.{}", &all[..all.len() - 2], &all[all.len() - 2..])
        .parse()
        .unwrap()
}

/// Every amount cell, integer then decimal, for one frame.
fn amount_cells(scene: &Scene) -> Vec<Cell> {
    let mut all = cells(scene, Id::AmountInt);
    all.extend(cells(scene, Id::AmountDec));
    all
}

/// Shared check: a rolling cell shows `d` above `d + 1 (mod 10)` — forward only, 9 → 0 is one step.
fn assert_rolls_forward(cell: &Cell, what: &str) {
    match cell.digits.as_slice() {
        [_] => {}
        [(up, _), (down, _)] => {
            let (u, d) = (up.to_digit(10).unwrap(), down.to_digit(10).unwrap());
            assert_eq!(d, (u + 1) % 10, "{what}: rolling {up} → {down} is not one step forward");
        }
        other => panic!("{what}: {} digits in one cell", other.len()),
    }
}

fn wish_text(secs: u32) -> String {
    // proto:351, hours not zero-padded.
    format!("{} 小时 {} 分 {} 秒", secs / 3600, secs % 3600 / 60, secs % 60)
}

// ---------- five states (proto:364-387, ST table) ----------

struct StateCase {
    name: &'static str,
    now: Now,
    chip: &'static str,
    bg: Color,
    fg: Color,
    /// Countdown icon and text; `None` = no countdown.
    countdown: Option<(Icon, &'static str)>,
}

fn state_cases() -> Vec<StateCase> {
    vec![
        // 08:00 → 1 h until 09:00 (proto:352 counts to the start before work).
        StateCase {
            name: "未上班",
            now: at(hms(8, 0, 0.0)),
            chip: "未开工",
            bg: Color::rgba(0, 0, 0, 0.07),
            fg: Color::hex(0x6B6B6B, 1.0),
            countdown: Some((Icon::ClockIn, "01:00:00")),
        },
        // 10:00 → 8 h until 18:00.
        StateCase {
            name: "上班中",
            now: at(hms(10, 0, 0.0)),
            chip: "搬砖中",
            bg: Color::rgba(31, 74, 49, 0.12),
            fg: Color::hex(0x1F4A31, 1.0),
            countdown: Some((Icon::ClockOut, "08:00:00")),
        },
        // 12:30 → 5 h 30 min until 18:00.
        StateCase {
            name: "午休中",
            now: at(hms(12, 30, 0.0)),
            chip: "回血中",
            bg: Color::rgba(214, 150, 40, 0.18),
            fg: Color::hex(0x8A5A10, 1.0),
            countdown: Some((Icon::ClockOut, "05:30:00")),
        },
        StateCase {
            name: "已下班",
            now: at(hms(18, 30, 0.0)),
            chip: "已收工",
            bg: Color::rgba(176, 128, 40, 0.16),
            fg: Color::hex(0x7A5518, 1.0),
            countdown: None,
        },
        // 2026-11-14 is a Saturday, not in Mon–Fri.
        StateCase {
            name: "休息日",
            now: at_on(SATURDAY, hms(10, 0, 0.0)),
            chip: "躺平中",
            bg: Color::rgba(70, 95, 130, 0.13),
            fg: Color::hex(0x3F5677, 1.0),
            countdown: None,
        },
    ]
}

#[test]
fn chip_text_and_colours_follow_the_status_table() {
    for case in state_cases() {
        let mut w = start(base(true), case.now);
        let s = frame(&mut w, case.now);
        assert_eq!(text(&s, Id::Chip), case.chip, "{}", case.name);
        assert_color(
            fill(&s, Id::Chip),
            case.bg,
            &format!("{} chip background (proto:365-369)", case.name),
        );
        assert_color(
            text_color(&s, Id::Chip),
            case.fg,
            &format!("{} chip text (proto:365-369)", case.name),
        );
        // The dot is `currentColor` (proto:32), i.e. the chip's text colour; alpha is the breath.
        let dot = fill(&s, Id::ChipDot);
        assert_color(
            Color { a: case.fg.a, ..dot },
            case.fg,
            &format!("{} dot colour", case.name),
        );
    }
}

#[test]
fn chip_text_is_the_same_in_the_mini_view() {
    for case in state_cases() {
        let mut w = start(base(false), case.now);
        let s = frame(&mut w, case.now);
        assert_eq!(text(&s, Id::Chip), case.chip, "{} (mini)", case.name);
        assert_color(
            fill(&s, Id::Chip),
            case.bg,
            &format!("{} chip background (mini)", case.name),
        );
    }
}

#[test]
fn breathing_dot_runs_only_while_working() {
    // proto:377: opacity 1 → 0.3, duration 1, sine.inOut, repeat -1, yoyo. With sine.inOut = (1 − cos πp)/2
    // and a triangle-wave p, the opacity is exactly 0.65 + 0.35·cos(π(t − t0)) for some phase t0. So,
    // independent of when the breath started: o(t) + o(t+1) = 1.3, o(t+2) = o(t), and
    // (o(t) − 0.65)² + (o(t+0.5) − 0.65)² = 0.35².
    let t0 = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t0));
    let o: Vec<f64> = (0..=80)
        .map(|k| fill(&frame(&mut w, at(t0 + k as f64 * 0.05)), Id::ChipDot).a as f64)
        .collect();
    for (k, win) in o.windows(41).enumerate() {
        let (a, half, one, two) = (win[0], win[10], win[20], win[40]);
        let what = |rule: &str| format!("t0 + {:.2} s: {rule}", k as f64 * 0.05);
        assert!(
            (0.3 - 1e-4..=1.0 + 1e-4).contains(&a),
            "{}",
            what(&format!("opacity {a} outside [0.3, 1]"))
        );
        assert_near(a + one, 1.3, 1e-3, &what("half a period later the opacity mirrors"));
        assert_near(two, a, 1e-3, &what("the period is 2 s"));
        assert_near(
            (a - 0.65).powi(2) + (half - 0.65).powi(2),
            0.35 * 0.35,
            1e-3,
            &what("sine.inOut shape"),
        );
    }

    // Every other state: a steady dot at full opacity (proto:376).
    for case in state_cases().into_iter().filter(|c| c.name != "上班中") {
        let mut w = start(base(true), case.now);
        for k in 0..=8 {
            let now = at_on(case.now.wall.date, case.now.wall.secs + k as f64 * 0.25);
            assert_near(fill(&frame(&mut w, now), Id::ChipDot).a as f64, 1.0, 1e-4, case.name);
        }
    }
}

#[test]
fn countdown_icon_and_target_per_state() {
    // proto:365-369 `cd`: "on" (briefcase, to the start) before work; "off" (door, to the end) at work and
    // at lunch; none after work and on a day off. Format HH:MM:SS (proto:342).
    for expanded in [true, false] {
        for case in state_cases() {
            let mut w = start(base(expanded), case.now);
            let s = frame(&mut w, case.now);
            let what = format!("{} ({})", case.name, if expanded { "panel" } else { "mini" });
            match case.countdown {
                Some((want_icon, want_text)) => {
                    assert_eq!(icon(&s, Id::Countdown), want_icon, "{what}");
                    assert_eq!(text(&s, Id::Countdown), want_text, "{what}");
                }
                None => assert_eq!(s.find(Id::Countdown).count(), 0, "{what}: countdown must be absent"),
            }
        }
    }
}

#[test]
fn speed_line_only_while_working() {
    // proto:121 shows four decimals ("↑ ¥0.0305/s"); here 1080 / 3600 = 0.3 a second. proto:380.
    for case in state_cases() {
        let mut w = start(base(true), case.now);
        let s = frame(&mut w, case.now);
        if case.name == "上班中" {
            assert_eq!(text(&s, Id::Speed), "↑ ¥0.3000/s");
        } else {
            assert!(!visible(&s, Id::Speed), "{}: speed must not show", case.name);
        }
    }
}

const TIMELINE: [Id; 8] = [
    Id::TimelineTrack,
    Id::TimelineDone,
    Id::TimelineLunch,
    Id::TimelineLunchIcon,
    Id::TimelineTicks,
    Id::TimelineNow,
    Id::TimelineStart,
    Id::TimelineEnd,
];

#[test]
fn day_off_replaces_the_timeline_with_one_line() {
    // proto:116, proto:381.
    let now = at_on(SATURDAY, hms(10, 0, 0.0));
    let mut w = start(base(true), now);
    let s = frame(&mut w, now);
    assert_eq!(text(&s, Id::RestText), "休息日 · 别回消息");
    for id in TIMELINE {
        assert!(!visible(&s, id), "{id:?} must be hidden on a day off");
    }

    let now = at(hms(10, 0, 0.0));
    let mut w = start(base(true), now);
    let s = frame(&mut w, now);
    assert!(!visible(&s, Id::RestText), "no rest text on a workday");
    assert!(visible(&s, Id::TimelineTrack));
}

#[test]
fn timeline_lunch_segment_follows_the_lunch_switch() {
    // proto:358-360: at(s) = 20 + 320·(s − start)/(end − start). Day 09:00–18:00 = 32400 s.
    // Lunch 12:00 → 20 + 320·3/9 = 126.667; 13:00 → 20 + 320·4/9 = 162.222; width 35.556;
    // the bowl icon (14 wide) is centred on 144.444.
    let now = at(hms(10, 0, 0.0));
    let mut w = start(base(true), now);
    let s = frame(&mut w, now);
    let lunch = s.rect(Id::TimelineLunch).expect("lunch segment");
    assert_near(lunch.x as f64, 126.667, 0.01, "lunch segment x");
    assert_near(lunch.w as f64, 35.556, 0.01, "lunch segment width");
    let bowl = s.rect(Id::TimelineLunchIcon).expect("lunch icon");
    assert_near((bowl.x + bowl.w / 2.0) as f64, 144.444, 0.01, "lunch icon centre");

    let mut w = start(
        Settings {
            lunch_enabled: false,
            ..base(true)
        },
        now,
    );
    let s = frame(&mut w, now);
    assert!(!visible(&s, Id::TimelineLunch), "no lunch segment with lunch off");
    assert!(!visible(&s, Id::TimelineLunchIcon), "no lunch icon with lunch off");
    assert!(visible(&s, Id::TimelineTrack));
}

// ---------- money: settle, tween, odometer (proto:285-326) ----------

#[test]
fn amount_settles_once_a_second_with_power1_out() {
    // Mini view, where digits jump, so the shown value is readable on every frame.
    // 10:00:00 = 3600 s worked = 1080.0; 10:00:01 = 1080.3. The settle at the first tick of 10:00:01
    // tweens 1080.0 → 1080.3 with power1.out over 0.9 s (proto:321, spec story 2).
    let t = hms(10, 0, 1.0);
    let mut w = start(base(false), at(t - 1.0));
    assert_near(
        amount(&frame(&mut w, at(t - 1.0))),
        1080.0,
        1.1e-4,
        "at rest before the settle",
    );
    for (dt, want) in [
        (0.0, 1080.0),
        (0.3, 1080.0 + 0.3 * power1_out(0.3 / 0.9)), // 1080.1667
        (0.45, 1080.0 + 0.3 * power1_out(0.5)),      // 1080.225
        (0.6, 1080.0 + 0.3 * power1_out(0.6 / 0.9)), // 1080.2667
        (0.9, 1080.3),
        (0.99, 1080.3), // nothing moves between settles
    ] {
        // Several ticks inside one second must not restart the tween.
        assert_near(
            amount(&frame(&mut w, at(t + dt))),
            want,
            1.1e-4,
            &format!("10:00:01 + {dt} s"),
        );
    }
    // Next second: 1080.3 → 1080.6.
    assert_near(
        amount(&frame(&mut w, at(t + 1.45))),
        1080.3 + 0.3 * 0.75,
        1.1e-4,
        "10:00:02 + 0.45 s",
    );
    assert_near(
        amount(&frame(&mut w, at(t + 1.95))),
        1080.6,
        1.1e-4,
        "10:00:02 + 0.95 s",
    );
}

#[test]
fn mini_digits_jump_and_keep_their_cells() {
    // proto:314: the odometer only rolls in the panel; in the mini every cell shows exactly one digit.
    // 10:00:04 settles 1080.9 → 1081.2, which changes every place from the tenths up to the ones.
    let t = hms(10, 0, 4.0);
    let mut w = start(base(false), at(t - 1.0));
    let scenes = frames(&mut w, t, 240);
    let xs: Vec<f32> = amount_cells(&scenes[0]).iter().map(|c| c.clip.x).collect();
    for (i, s) in scenes.iter().enumerate() {
        amount(s); // panics if any cell shows two digits
        let now: Vec<f32> = amount_cells(s).iter().map(|c| c.clip.x).collect();
        assert_eq!(now, xs, "frame {i}: digit cells moved sideways");
    }
    assert_near(amount(&scenes[239]), 1081.2, 1.1e-4, "settled");
}

#[test]
fn panel_odometer_rolls_forward_and_snaps_fast_places() {
    // Rate 0.3/s. proto:302 snaps place k (k = 0 for the 4th decimal) when 0.3·10⁴/10^k > 10:
    // 1e-4 (3000/s), 1e-3 (300/s), 1e-2 (30/s) snap; tenths (3/s) and ones (0.3/s) roll.
    // 10:00:04 settles 1080.9 → 1081.2: the tenths roll 9 → 0 → 1 → 2, the ones 0 → 1.
    let t = hms(10, 0, 4.0);
    let mut w = start(base(true), at(t - 1.0));
    let scenes = frames(&mut w, t, 240);
    let xs: Vec<f32> = amount_cells(&scenes[0]).iter().map(|c| c.clip.x).collect();
    assert_eq!(xs.len(), 8, "four integer and four decimal cells");
    let (mut tenths_rolled, mut nine_to_zero, mut ones_rolled) = (false, false, false);
    for (i, s) in scenes.iter().enumerate() {
        let int = cells(s, Id::AmountInt);
        let dec = cells(s, Id::AmountDec);
        let now: Vec<f32> = int.iter().chain(&dec).map(|c| c.clip.x).collect();
        assert_eq!(now, xs, "frame {i}: digit cells moved sideways (tabular cells)");
        for c in int.iter().chain(&dec) {
            assert_rolls_forward(c, &format!("frame {i}"));
        }
        for (place, c) in dec.iter().enumerate().skip(1) {
            assert_eq!(
                c.digits.len(),
                1,
                "frame {i}: decimal place {} changes >10×/s and must snap",
                place + 1
            );
        }
        tenths_rolled |= dec[0].digits.len() == 2;
        nine_to_zero |= matches!(dec[0].digits.as_slice(), [('9', _), ('0', _)]);
        ones_rolled |= int[3].digits.len() == 2;
    }
    assert!(tenths_rolled, "the tenths change 3×/s and must roll");
    assert!(nine_to_zero, "9 → 0 rolls through a full step");
    assert!(ones_rolled, "the ones must roll");
}

#[test]
fn panel_roll_takes_0_3_s_with_power2_out() {
    // proto:305: one digit step is a 0.3 s power2.out tween of the strip position. The ones cell of
    // 1080.9 → 1081.2 steps exactly once, at some instant t0 between two sampled frames.
    let t = hms(10, 0, 4.0);
    let mut w = start(base(true), at(t - 1.0));
    let scenes = frames(&mut w, t, 240);
    let ones: Vec<Cell> = scenes.iter().map(|s| cells(s, Id::AmountInt).remove(3)).collect();
    let first = ones
        .iter()
        .position(|c| c.digits.len() == 2)
        .expect("the ones cell rolls");
    assert!(
        first > 0,
        "the roll starts after the settle, when the shown value crosses 1081"
    );
    let rest_y = ones[first - 1].digits[0].1;
    assert_eq!(ones[first - 1].digits[0].0, '0');

    // t0 ∈ (frame first−1, frame first]. 0.1 s after `first`, the elapsed roll time is in [0.1, 0.1 + 1/FPS).
    let probe = &ones[first + 24];
    let [(up, up_y), (down, down_y)] = probe.digits.as_slice() else {
        panic!("still rolling 0.1 s in")
    };
    assert_eq!((*up, *down), ('0', '1'));
    let frac = ((rest_y - up_y) / (down_y - up_y)) as f64;
    let (lo, hi) = (power2_out(0.1 / 0.3), power2_out((0.1 + 1.0 / FPS) / 0.3));
    assert!(
        frac >= lo - 2e-3 && frac <= hi + 2e-3,
        "roll fraction {frac} not in power2.out window [{lo}, {hi}]"
    );

    assert_eq!(
        ones[first - 1 + 71].digits.len(),
        2,
        "still rolling just under 0.3 s after the step began"
    );
    assert_eq!(
        ones[first + 73]
            .digits
            .as_slice()
            .iter()
            .map(|d| d.0)
            .collect::<String>(),
        "1",
        "landed after 0.3 s"
    );
}

#[test]
fn month_total_moves_with_today() {
    // 11:59:58 = 3 h − 2 s worked = 3239.4; the settles at 11:59:59 and 12:00:00 add 0.3 each, then lunch
    // stops the money at 3240.0. The month total is always 51840 + today (spec story 9, proto:315).
    let t = hms(11, 59, 58.0);
    let mut w = start(base(true), at(t));
    let s = frame(&mut w, at(t));
    let (today0, month0) = (amount(&s), month(&s));
    assert_near(today0, 3239.4, 1.1e-4, "today before");
    assert_near(month0, MONTH_BASE + 3239.4, 0.011, "month before");

    for k in 1..=90 {
        frame(&mut w, at(t + k as f64 * 0.05));
    }
    let s = frame(&mut w, at(t + 4.5)); // 12:00:02.5, every roll has landed
    let (today1, month1) = (amount(&s), month(&s));
    assert_near(today1, 3240.0, 1.1e-4, "today after");
    assert_near(month1, MONTH_BASE + 3240.0, 0.011, "month after");
    assert_near(
        month1 - month0,
        today1 - today0,
        0.011,
        "month and today grow by the same amount",
    );
}

// ---------- coin flash (proto:323, proto:328-336) ----------

struct Flash {
    max_coin_w: f32,
    coin_centres: Vec<(f32, f32)>,
    ring_seen: bool,
    max_ring_w: f32,
    max_ring_alpha: f32,
    shine_seen: bool,
}

fn flash(scenes: &[Scene]) -> Flash {
    let mut f = Flash {
        max_coin_w: 0.0,
        coin_centres: Vec::new(),
        ring_seen: false,
        max_ring_w: 0.0,
        max_ring_alpha: 0.0,
        shine_seen: false,
    };
    for s in scenes {
        if let Some(r) = s.rect(Id::Coin) {
            f.max_coin_w = f.max_coin_w.max(r.w);
            f.coin_centres.push((r.x + r.w / 2.0, r.y + r.h / 2.0));
        }
        for item in s.find(Id::CoinRing) {
            if let (Some(a), Kind::Fill { rect, .. } | Kind::Border { rect, .. }) = (alpha(&item.kind), &item.kind)
                && a > 0.01
            {
                f.ring_seen = true;
                f.max_ring_w = f.max_ring_w.max(rect.w);
                f.max_ring_alpha = f.max_ring_alpha.max(a);
            }
        }
        f.shine_seen |= visible(s, Id::CoinShine);
    }
    f
}

/// Width tolerance for the sampled peak: back.out(3) leaves the peak at ~6/0.35 per second of
/// progress, ×0.15 of scale, × 1/240 s ≈ 0.011 of scale.
const PEAK_TOL: f32 = 0.6;

#[test]
fn panel_coin_flashes_three_layers_on_a_whole_yuan() {
    // 10:00:04 settles 1080.9 → 1081.2: the shown value crosses 1081 (proto:323).
    // Panel coin 46 at (278, 180), centre (301, 203) (proto:196). Pop to 1.15 (proto:332), ring from
    // scale 1 / opacity 0.8 to 1.6 / 0 (proto:335), shine sweep (proto:334).
    let t = hms(10, 0, 4.0);
    let mut w = start(base(true), at(t - 1.0));
    let f = flash(&frames(&mut w, t, 240));
    assert!(
        (f.max_coin_w - 46.0 * 1.15).abs() < PEAK_TOL,
        "coin peak width {} ≠ 52.9",
        f.max_coin_w
    );
    for (x, y) in &f.coin_centres {
        assert!(
            (x - 301.0).abs() < 0.01 && (y - 203.0).abs() < 0.01,
            "coin scales about its centre, got ({x}, {y})"
        );
    }
    assert!(f.ring_seen, "ring layer");
    assert!(
        f.max_ring_w > 46.0 && f.max_ring_w <= 46.0 * 1.6 + PEAK_TOL,
        "ring width {}",
        f.max_ring_w
    );
    assert!(
        f.max_ring_alpha > 0.7 && f.max_ring_alpha <= 0.8 + 1e-3,
        "ring opacity {}",
        f.max_ring_alpha
    );
    assert!(f.shine_seen, "shine layer");
}

#[test]
fn no_flash_without_crossing_a_whole_yuan() {
    // 10:00:02 settles 1080.6 → 1080.9: no whole yuan crossed.
    let t = hms(10, 0, 2.0);
    for (expanded, d) in [(true, 46.0), (false, 28.0)] {
        let mut w = start(base(expanded), at(t - 1.0));
        let f = flash(&frames(&mut w, t, 240));
        assert!((f.max_coin_w - d).abs() < 1e-3, "coin stays {d}, peak {}", f.max_coin_w);
        assert!(!f.ring_seen && !f.shine_seen, "no ring or shine");
    }
}

#[test]
fn mini_coin_only_pops_to_1_1() {
    // Mini coin 28 at (20, 74), centre (34, 88) (proto:185); a small pop only (proto:329-330).
    let t = hms(10, 0, 4.0);
    let mut w = start(base(false), at(t - 1.0));
    let f = flash(&frames(&mut w, t, 240));
    assert!(
        (f.max_coin_w - 28.0 * 1.1).abs() < PEAK_TOL,
        "coin peak width {} ≠ 30.8",
        f.max_coin_w
    );
    for (x, y) in &f.coin_centres {
        assert!(
            (x - 34.0).abs() < 0.01 && (y - 93.0).abs() < 0.01,
            "coin scales about its centre, got ({x}, {y})"
        );
    }
    assert!(!f.ring_seen, "no ring in the mini view");
    assert!(!f.shine_seen, "no shine in the mini view");
}

#[test]
fn coin_flash_inside_settings_follows_the_view_it_came_from() {
    // proto:329 uses `origin` while the settings page is open. Opened from mini at 10:00:03.2, the
    // crossing at 10:00:04 must give the mini pop: never above 1.1 × 28, no ring, no shine.
    // The coin sits under the settings page; if the scene omits it there, only the ring/shine check bites.
    let t = hms(10, 0, 4.0);
    let mut w = start(base(false), at(t - 1.0));
    open_settings(&mut w, at(t - 0.8));
    let f = flash(&frames(&mut w, t, 240));
    assert!(
        f.max_coin_w <= 28.0 * 1.1 + PEAK_TOL,
        "coin peak width {} exceeds the mini pop",
        f.max_coin_w
    );
    assert!(!f.ring_seen && !f.shine_seen, "no ring or shine when opened from mini");
}

// ---------- wish (proto:141-146, proto:350-351, spec stories 18-20) ----------

#[test]
fn wish_shows_progress_and_remaining_time_to_the_second() {
    // 10:00:00: earned 1080 of 2500 → progress 0.432; remaining (2500 − 1080) / 0.3 = 4733.33 s
    // = 1 h 18 min 53 s. One working second later: 1419.7 / 0.3 = 4732.33 s → 1 h 18 min 52 s.
    let t = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t));
    let s = frame(&mut w, at(t));
    assert_eq!(text(&s, Id::WishName), "一件冲锋衣");
    assert_eq!(text(&s, Id::WishRemaining), wish_text(4733));
    let (fill, track) = (
        s.rect(Id::WishFill).expect("wish fill"),
        s.rect(Id::WishTrack).expect("wish track"),
    );
    assert_near((fill.w / track.w) as f64, 0.432, 1e-3, "wish progress");
    assert_eq!(text(&frame(&mut w, at(t + 1.0)), Id::WishRemaining), wish_text(4732));
}

#[test]
fn reached_wish_shows_no_countdown() {
    // 11:30: 2.5 h × 1080 = 2700 ≥ 2500.
    let t = hms(11, 30, 0.0);
    let mut w = start(base(true), at(t));
    let s = frame(&mut w, at(t));
    let shown = text(&s, Id::WishRemaining);
    assert!(!shown.contains('-'), "negative remaining time: {shown}");
    assert!(
        !shown.contains('秒'),
        "a reached wish shows the reached state, not a countdown: {shown}"
    );
    let (fill, track) = (
        s.rect(Id::WishFill).expect("wish fill"),
        s.rect(Id::WishTrack).expect("wish track"),
    );
    assert_near((fill.w / track.w) as f64, 1.0, 1e-3, "full wish bar");
}

// ---------- settings validation and saving (spec stories 34, 39, 40) ----------

#[test]
fn invalid_settings_are_not_saved() {
    let cases = [
        (Field::MonthlySalary, ""),
        (Field::MonthlySalary, "-1"),
        (Field::MonthlySalary, "abc"),
        (Field::PayDays, ""),
        (Field::PayDays, "-24"),
        (Field::PayDays, "x"),
        (Field::GoalAmount, ""),
        (Field::GoalAmount, "-100"),
        (Field::GoalAmount, "abc"),
        (Field::WorkStart, "ab:cd"),
        // End before start (09:00).
        (Field::WorkEnd, "08:00"),
    ];
    for (field, input) in cases {
        let t = hms(10, 0, 0.0);
        let mut w = start(base(true), at(t));
        let now = open_settings(&mut w, at(t));
        w.take_ops();
        type_into(&mut w, field, input, now);
        click(&mut w, Id::SaveButton, now);
        w.tick(at(t + 1.2));
        let ops = w.take_ops();
        assert!(saved(&ops).is_none(), "{field:?} = {input:?} must not be saved");
        assert_eq!(
            w.view(),
            View::Settings,
            "{field:?} = {input:?}: stays on the settings page"
        );
        assert_eq!(w.settings(), &base(true), "{field:?} = {input:?}: settings unchanged");
    }
}

#[test]
fn valid_save_recomputes_the_amount() {
    // Mini view (digits readable). Salary 414720 / 24 = 17280 a day / 8 h = 2160 an hour = 0.6 a second.
    // After saving, the settle at 10:00:01 targets 3601 s × 0.6 = 2160.6.
    let t = hms(10, 0, 0.0);
    let mut w = start(base(false), at(t));
    let now = open_settings(&mut w, at(t));
    type_into(&mut w, Field::MonthlySalary, "414720", now);
    click(&mut w, Id::SaveButton, now);
    let want = Settings {
        monthly_salary: 414720.0,
        ..base(false)
    };
    assert_eq!(saved(&w.take_ops()), Some(&want));
    assert_eq!(w.settings(), &want);

    w.tick(at(t + 1.0));
    w.tick(at(t + 1.2)); // back in mini: the 0.5 s transition ended at t + 1.1
    assert_eq!(w.view(), View::Mini, "save returns to the view it came from");
    assert_near(
        amount(&frame(&mut w, at(t + 1.95))),
        2160.6,
        1.1e-4,
        "amount under the new salary",
    );
}

#[test]
fn valid_save_recomputes_state_countdown_and_wish() {
    // Start moved to 10:30: at 10:00:02 it is before work again. Countdown 1798 s = 00:29:58.
    // Day 10:30–18:00 minus lunch = 6.5 h = 23400 s for 8640, so the wish needs 2500 / 8640 × 23400
    // = 6770.83 s = 1 h 52 min 50 s.
    let t = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t));
    let now = open_settings(&mut w, at(t));
    type_into(&mut w, Field::WorkStart, "10:30", now);
    click(&mut w, Id::SaveButton, now);
    let want = Settings {
        work_start: hm(10, 30),
        ..base(true)
    };
    assert_eq!(saved(&w.take_ops()), Some(&want));

    w.tick(at(t + 1.0));
    let s = frame(&mut w, at(t + 2.0));
    assert_eq!(w.view(), View::Panel);
    assert_eq!(text(&s, Id::Chip), "未开工");
    assert_eq!(icon(&s, Id::Countdown), Icon::ClockIn);
    assert_eq!(text(&s, Id::Countdown), "00:29:58");
    assert_eq!(text(&s, Id::WishRemaining), wish_text(6770));
}

#[test]
fn lunch_times_ignore_edits_when_the_lunch_switch_is_off() {
    // proto:72, proto:408: switching lunch off dims the lunch fields and makes them uneditable.
    let t = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t));
    let now = open_settings(&mut w, at(t));
    click(&mut w, Id::Toggle(Toggle::Lunch), now);
    type_into(&mut w, Field::LunchStart, "11:00", now);
    let shown = texts(&frame(&mut w, now), Id::Field(Field::LunchStart));
    assert!(
        shown.iter().any(|s| s == "12:00"),
        "lunch start still shows 12:00, got {shown:?}"
    );
    assert!(
        !shown.iter().any(|s| s.contains("11")),
        "the edit was rejected, got {shown:?}"
    );

    click(&mut w, Id::SaveButton, now);
    let want = Settings {
        lunch_enabled: false,
        ..base(true)
    };
    assert_eq!(saved(&w.take_ops()), Some(&want), "lunch off, times untouched");
}

#[test]
fn ambient_is_the_breath_and_the_money_but_not_a_view_change() {
    // The Shell draws ambient animations at a lower frame rate and everything the pointer starts at the full one.
    let t0 = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t0));
    frame(&mut w, at(t0 + 5.0));
    assert!(w.ambient(at(t0 + 5.0)), "working: the dot breathes and the amount runs");
    click(&mut w, Id::MiniButton, at(t0 + 5.0));
    assert!(
        w.animating(at(t0 + 5.1)) && !w.ambient(at(t0 + 5.1)),
        "a view change is not ambient"
    );
    frame(&mut w, at(t0 + 6.0)); // the tick that ends the change
    assert!(w.ambient(at(t0 + 6.0)), "ambient again once the view has settled");
    // Button motion runs at the full rate: pointer feedback and the pin's state change (ticket 23).
    let pin = frame(&mut w, at(t0 + 6.0)).rect(Id::Pin).expect("pin");
    w.pointer(Pointer::Move, pin.x + 8.0, pin.y + 8.0, at(t0 + 6.0));
    assert!(
        !w.ambient(at(t0 + 6.05)),
        "a plate growing under the pointer is not ambient"
    );
    frame(&mut w, at(t0 + 6.5));
    assert!(w.ambient(at(t0 + 6.5)), "ambient again once the plate rests");
    click(&mut w, Id::Pin, at(t0 + 6.5));
    for dt in [0.0, 0.2, 0.44] {
        frame(&mut w, at(t0 + 6.5 + dt));
        assert!(
            w.animating(at(t0 + 6.5 + dt)) && !w.ambient(at(t0 + 6.5 + dt)),
            "the pin's change is not ambient, {dt} s in"
        );
    }
    frame(&mut w, at(t0 + 7.2));
    assert!(w.ambient(at(t0 + 7.2)), "ambient again once the pin rests");
    // Nothing moves on a day off: neither animating nor ambient.
    let off = state_cases()
        .into_iter()
        .find(|c| c.name != "上班中" && !start(base(true), c.now).animating(c.now));
    let off = off.expect("a state at rest");
    assert!(!start(base(true), off.now).ambient(off.now), "{}", off.name);
    // Off work a button animation is all that moves: frames while it plays, none once it has ended.
    let mut w = start(base(true), off.now);
    let later = |dt: f64| at_on(off.now.wall.date, off.now.wall.secs + dt);
    click(&mut w, Id::Pin, off.now);
    assert!(w.animating(later(0.1)) && !w.ambient(later(0.1)), "{}", off.name);
    frame(&mut w, later(0.6));
    assert!(!w.animating(later(0.6)), "no frames after the pin has come to rest");
}

#[test]
fn rapid_clicks_leave_every_button_at_rest_in_its_state() {
    // Ticket 23: presses cut into running changes, pointer feedback waits for them, and whatever the
    // order, each button ends on the look of its state, exactly as a freshly started widget draws it.
    let t0 = hms(10, 0, 0.0);
    let mut w = start(base(true), at(t0));
    let t = std::cell::Cell::new(t0);
    let press = |w: &mut Widget, id: Id, gap: f64| {
        let r = frame(w, at(t.get()))
            .rect(id)
            .unwrap_or_else(|| panic!("{id:?} is not in the scene"));
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        w.pointer(Pointer::Move, x, y, at(t.get()));
        w.pointer(Pointer::Down, x, y, at(t.get()));
        w.pointer(Pointer::Up, x, y, at(t.get() + 0.02));
        w.pointer(Pointer::Move, x + 40.0, y + 40.0, at(t.get() + 0.03)); // away while the change plays
        t.set(t.get() + gap);
    };
    for _ in 0..7 {
        press(&mut w, Id::Pin, 0.05);
    }
    press(&mut w, Id::MiniButton, 0.1);
    press(&mut w, Id::Gear, 0.1); // ignored: the view is changing
    press(&mut w, Id::Pin, 0.5); // the pin is not
    assert_eq!(w.view(), View::Mini);
    for _ in 0..3 {
        press(&mut w, Id::ExpandButton, 0.55);
        press(&mut w, Id::MiniButton, 0.55);
    }
    for _ in 0..2 {
        press(&mut w, Id::Gear, 0.3); // opens, then a press mid-way that is ignored
    }
    assert_eq!(w.view(), View::Settings);
    t.set(t.get() + 0.3);
    press(&mut w, Id::Gear, 0.55);
    press(&mut w, Id::Close, 0.1);
    assert_eq!(w.view(), View::Mini);
    assert!(w.settings().topmost, "eight clicks on the pin");
    let t = t.get();
    w.pointer(Pointer::Leave, 0.0, 0.0, at(t));
    let later = at(t + 1.0);
    let s = frame(&mut w, later);
    let fresh = start(w.settings().clone(), later).scene(later);
    for id in [Id::Pin, Id::Gear, Id::Close, Id::ExpandButton, Id::MiniButton] {
        let items = |s: &Scene| s.find(id).cloned().collect::<Vec<_>>();
        assert_eq!(items(&s), items(&fresh), "{id:?}");
    }
    frame(&mut w, at(t + 1.1));
    assert!(w.ambient(at(t + 1.1)), "only the money and the dot still move");
}
