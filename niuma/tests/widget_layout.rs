//! Ticket 04: widget model — rest layout, mini ↔ panel morph, settings navigation, hit-testing.
//!
//! Every expected number comes from `spike/proto-morph/index.html` (`SPEC`, the CSS, `morph`,
//! `openSettings`, `closeSettings`, `go`, `textTarget`); comments name the source. Text width comes
//! from a fake measurer (chars × size × 0.5), so width-dependent positions are derived from it.

// Test helpers may unwrap: a failure here is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use niuma::salary::{Date, DateTime, Settings, hm};
use niuma::scene::{Align, Color, Font, Id, Kind, Rect, Scene, TextMeasure};
use niuma::widget::{Now, Pointer, View, Widget, WindowOp};

// ---------- harness ----------

struct FakeMeasure;
impl TextMeasure for FakeMeasure {
    fn width(&self, text: &str, _font: Font, size: f32, _weight: u16) -> f32 {
        fake_width(text, size)
    }
}
fn fake_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.5
}

/// `t` seconds after the start: Tuesday 2026-11-10 11:00:00, a workday, inside working hours.
fn at(t: f64) -> Now {
    Now {
        wall: DateTime {
            date: Date::new(2026, 11, 10),
            secs: hm(11, 0) as f64 + t,
        },
        mono: 100.0 + t,
    }
}

fn widget(expanded: bool) -> Widget {
    Widget::new(
        Settings {
            goal_name: "轻舟".into(),
            goal_amount: 2500.0,
            goal_started_at: Some(DateTime::new(2026, 11, 10, 10, 30, 0.0)),
            is_expanded: expanded,
            ..Settings::default()
        },
        Box::new(FakeMeasure),
        at(0.0),
    )
}

/// Starts at `t = 0`, ticks to `t = 1`, drops the start-up ops. Interactions start at `T0`.
const T0: f64 = 1.0;
fn ready(expanded: bool) -> Widget {
    let mut w = widget(expanded);
    w.tick(at(T0));
    w.take_ops();
    w
}

fn frame(w: &mut Widget, t: f64) -> Scene {
    w.tick(at(t));
    w.scene(at(t))
}

fn click_at(w: &mut Widget, x: f32, y: f32, t: f64) {
    w.tick(at(t));
    w.pointer(Pointer::Down, x, y, at(t));
    w.pointer(Pointer::Up, x, y, at(t));
}

fn click(w: &mut Widget, id: Id, t: f64) {
    let s = frame(w, t);
    let (x, y) = centre(&s, id);
    click_at(w, x, y, t);
}

#[derive(Debug)]
struct T {
    text: String,
    x: f32,
    y: f32,
    align: Align,
    size: f32,
    weight: u16,
    line_height: f32,
    color: Color,
}

fn texts(s: &Scene, id: Id) -> Vec<T> {
    s.find(id)
        .filter_map(|i| match &i.kind {
            Kind::Text {
                text,
                x,
                y,
                align,
                size,
                weight,
                line_height,
                color,
                ..
            } => Some(T {
                text: text.clone(),
                x: *x,
                y: *y,
                align: *align,
                size: *size,
                weight: *weight,
                line_height: *line_height,
                color: *color,
            }),
            _ => None,
        })
        .collect()
}
fn text(s: &Scene, id: Id) -> T {
    texts(s, id)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no text for {id:?}"))
}
fn fill(s: &Scene, id: Id) -> (Rect, f32, Color) {
    s.find(id)
        .find_map(|i| match i.kind {
            Kind::Fill { rect, radius, color } => Some((rect, radius, color)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no fill for {id:?}"))
}
fn image(s: &Scene, id: Id) -> Rect {
    s.find(id)
        .find_map(|i| match i.kind {
            Kind::Image { rect, .. } => Some(rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no image for {id:?}"))
}
fn icon(s: &Scene, id: Id) -> Rect {
    s.find(id)
        .find_map(|i| match i.kind {
            Kind::Icon { rect, .. } => Some(rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no icon for {id:?}"))
}
fn clips(s: &Scene, id: Id) -> Vec<Rect> {
    s.find(id)
        .filter_map(|i| match i.kind {
            Kind::PushClip { rect, .. } => Some(rect),
            _ => None,
        })
        .collect()
}
/// Box of a text item under the fake measurer.
fn text_box(t: &T) -> Rect {
    let w = fake_width(&t.text, t.size);
    let x = match t.align {
        Align::Left => t.x,
        Align::Center => t.x - w / 2.0,
        Align::Right => t.x - w,
    };
    Rect::new(x, t.y, w, t.line_height)
}
fn centre(s: &Scene, id: Id) -> (f32, f32) {
    let r = s.rect(id).unwrap_or_else(|| text_box(&text(s, id)));
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}
fn regions(ops: &[WindowOp]) -> Vec<Option<f32>> {
    ops.iter()
        .filter_map(|op| match op {
            WindowOp::SetRegion(r) => Some(*r),
            _ => None,
        })
        .collect()
}

/// power3.inOut, written out here rather than taken from the crate. GSAP's power3 is the quartic:
/// t<0.5: 8t⁴, else 1-(-2t+2)⁴/2.
fn ease(p: f64) -> f32 {
    (if p < 0.5 {
        8.0 * p.powi(4)
    } else {
        1.0 - (-2.0 * p + 2.0).powi(4) / 2.0
    }) as f32
}
/// Exact at both ends: `lerp(a, b, 1.0) == b`.
fn lerp(a: f32, b: f32, e: f32) -> f32 {
    a * (1.0 - e) + b * e
}
fn lerp_rect(a: Rect, b: Rect, e: f32) -> Rect {
    Rect::new(
        lerp(a.x, b.x, e),
        lerp(a.y, b.y, e),
        lerp(a.w, b.w, e),
        lerp(a.h, b.h, e),
    )
}

const EPS: f32 = 1e-3;
#[track_caller]
fn close(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() <= EPS, "{what}: got {got}, want {want}");
}
#[track_caller]
fn close_rect(got: Rect, want: Rect, what: &str) {
    let ok = [(got.x, want.x), (got.y, want.y), (got.w, want.w), (got.h, want.h)]
        .iter()
        .all(|(a, b)| (a - b).abs() <= EPS);
    assert!(ok, "{what}: got {got:?}, want {want:?}");
}
#[track_caller]
fn close_color(got: Color, want: Color, what: &str) {
    let ok = [(got.r, want.r), (got.g, want.g), (got.b, want.b), (got.a, want.a)]
        .iter()
        .all(|(a, b)| (a - b).abs() <= EPS);
    assert!(ok, "{what}: got {got:?}, want {want:?}");
}

// ---------- the prototype's SPEC (index.html lines 178–203) ----------

const INK: Color = Color::hex(0x1E1E1E, 1.0);
const MUTED: Color = Color::hex(0x6B6B6B, 1.0);
const WHITE: Color = Color::hex(0xFFFFFF, 1.0);
const GOLD: Color = Color::hex(0xECC66E, 1.0);
const GREEN: Color = Color::hex(0x1F4A31, 1.0);

struct Spec {
    h: f32,
    bg: Color,
    card: Rect,
    card_r: f32,
    card_bg: Color,
    chip_x: f32,
    chip_y: f32,
    chip_fs: f32,
    coin: Rect,
    amt_x: f32,
    base: f32,
    /// (size, colour, margin-right)
    cur: (f32, Color, f32),
    int: (f32, Color),
    dec: (f32, Color),
    bar: Rect,
    track: Color,
    fill: Color,
    pct_r: f32,
    pct_y: f32,
    pct_fw: u16,
    pct_c: Color,
    /// `None` = mini's `afterChip`.
    cd_r: Option<f32>,
    cd_y: f32,
    cd_fs: f32,
    cd_fw: u16,
    cd_c: Color,
    pin: f32,
    gear: f32,
}

// SPEC.mini
const MINI: Spec = Spec {
    h: 168.0,
    bg: Color::hex(0xFAF8F7, 1.0),
    card: Rect::new(0.0, 56.0, 360.0, 112.0),
    card_r: 0.0,
    card_bg: Color::hex(0xFAF8F7, 1.0),
    chip_x: 20.0,
    chip_y: 142.0,
    chip_fs: 12.0,
    coin: Rect::new(20.0, 79.0, 28.0, 28.0),
    amt_x: 54.0,
    base: 100.0,
    cur: (0.0, INK, 0.0),
    int: (34.0, INK),
    dec: (34.0, INK),
    bar: Rect::new(20.0, 110.0, 320.0, 4.0),
    track: Color::rgba(0, 0, 0, 0.12),
    fill: Color::hex(0x2B2B2B, 1.0),
    pct_r: 340.0,
    pct_y: 101.0,
    pct_fw: 400,
    pct_c: MUTED,
    cd_r: None,
    cd_y: 142.0,
    cd_fs: 13.0,
    cd_fw: 400,
    cd_c: MUTED,
    pin: 250.0,
    gear: 280.0,
};

// SPEC.panel
const PANEL: Spec = Spec {
    h: 472.0,
    bg: Color::hex(0xF7F6F3, 1.0),
    card: Rect::new(20.0, 164.0, 320.0, 136.0),
    card_r: 12.0,
    card_bg: GREEN,
    chip_x: 20.0,
    chip_y: 108.0,
    chip_fs: 14.0,
    coin: Rect::new(278.0, 180.0, 46.0, 46.0),
    amt_x: 36.0,
    base: 215.0,
    cur: (18.0, WHITE, 4.0),
    int: (40.0, WHITE),
    dec: (28.0, GOLD),
    bar: Rect::new(36.0, 262.0, 288.0, 6.0),
    track: Color::rgba(255, 255, 255, 0.2),
    fill: Color::hex(0xF2C46D, 1.0),
    pct_r: 324.0,
    pct_y: 246.0,
    pct_fw: 700,
    pct_c: WHITE,
    cd_r: Some(340.0),
    cd_y: 108.0,
    cd_fs: 22.0,
    cd_fw: 500,
    cd_c: INK,
    // Ticket 23: the pin and the gear no longer slide; they stay at the mini view's 250 and 280.
    pin: 250.0,
    gear: 280.0,
};

const PCT_FS: f32 = 13.0; // SPEC.*.pct.fs, same in both views
const ICON_Y: f32 = 19.0; // CSS .ico: top 19, 17×17
const ICON_D: f32 = 17.0;

/// `.stchip`: height 1.75em, padding .6em / .7em, dot .45em, gap .4em, radius .875em.
fn chip_rect(sp: &Spec, chip_text: &str) -> Rect {
    let fs = sp.chip_fs;
    Rect::new(
        sp.chip_x,
        sp.chip_y - fs * 0.875,
        fs * (0.6 + 0.45 + 0.4 + 0.7) + fake_width(chip_text, fs),
        fs * 1.75,
    )
}

/// Left of the countdown (its icon), from `textTarget`: mini = chip.x + chip width + 8 (`afterChip`);
/// panel = r − (icon 1.05em + gap .3em + text) (`#cd` CSS).
fn cd_left(sp: &Spec, chip_text: &str, cd_text: &str) -> f32 {
    match sp.cd_r {
        None => chip_rect(&MINI, chip_text).right() + 8.0,
        Some(r) => r - fake_width(cd_text, sp.cd_fs) - sp.cd_fs * (1.05 + 0.3),
    }
}

/// Text top from `textTarget`: y − fs × 0.65.
fn text_top(y: f32, fs: f32) -> f32 {
    y - fs * 0.65
}

// ---------- rest layout ----------

fn check_rest(s: &Scene, sp: &Spec) {
    close(s.height, sp.h, "visible height");
    close_color(fill(s, Id::Background).2, sp.bg, "background");

    // card: SPEC.*.card
    let (card, r, c) = fill(s, Id::Card);
    close_rect(card, sp.card, "card");
    close(r, sp.card_r, "card radius");
    close_color(c, sp.card_bg, "card colour");

    // chip: SPEC.*.chip + .stchip CSS
    let chip_t = text(s, Id::Chip);
    let fs = sp.chip_fs;
    let chip = chip_rect(sp, &chip_t.text);
    let (cr, crad, _) = fill(s, Id::Chip);
    close_rect(cr, chip, "chip");
    close(crad, fs * 0.875, "chip radius");
    close(chip_t.size, fs, "chip font size");
    assert_eq!(chip_t.weight, 700, "chip weight (.stchip font-weight 700)");
    close(chip_t.line_height, fs, "chip line height (line-height 1)");
    close(chip_t.x, chip.x + fs * (0.6 + 0.45 + 0.4), "chip text x");
    close(chip_t.y, chip.y + fs * 0.375, "chip text y (centred in 1.75em)");
    let (dot, drad, _) = fill(s, Id::ChipDot);
    close_rect(
        dot,
        Rect::new(chip.x + fs * 0.6, chip.y + fs * 0.65, fs * 0.45, fs * 0.45),
        "chip dot",
    );
    close(drad, fs * 0.225, "chip dot radius (circle)");

    // coin: SPEC.*.coin
    close_rect(image(s, Id::Coin), sp.coin, "coin");

    // amount: SPEC.*.amt; "¥" at amt.x, digits after it (+ margin-right); cells 1.2em tall with
    // vertical-align −.2em, so a cell spans baseline − 1em … baseline + .2em (CSS .cell).
    // `morph` sets #amt's top to base − int × .82 and the integer cells are the tallest thing on the
    // line, so that top is the integer cell top and the shared baseline sits at base + int × .18
    // (measured in the browser: integer cells start at 182 in the panel and 78 in the mini).
    let cur = text(s, Id::AmountCurrency);
    close(cur.x, sp.amt_x, "currency x");
    close(cur.size, sp.cur.0, "currency size");
    close_color(cur.color, sp.cur.1, "currency colour");
    let int_clip = clips(s, Id::AmountInt)[0];
    close(
        int_clip.x,
        sp.amt_x + fake_width("¥", sp.cur.0) + sp.cur.2,
        "first integer cell x",
    );
    close(int_clip.y, sp.base - sp.int.0 * 0.82, "integer cell top");
    close(int_clip.h, sp.int.0 * 1.2, "integer cell height");
    for t in texts(s, Id::AmountInt) {
        close(t.size, sp.int.0, "integer digit size");
        assert_eq!(t.weight, 700, "amount weight (#amt font-weight 700)");
        close_color(t.color, sp.int.1, "integer digit colour");
    }
    let dec_clip = *clips(s, Id::AmountDec).last().expect("decimal cells");
    close(dec_clip.y, sp.base + sp.int.0 * 0.18 - sp.dec.0, "decimal cell top");
    close(dec_clip.h, sp.dec.0 * 1.2, "decimal cell height");
    for t in texts(s, Id::AmountDec) {
        close(t.size, sp.dec.0, "decimal size");
        close_color(t.color, sp.dec.1, "decimal colour");
    }

    // progress bar: SPEC.*.bar
    let (track, _, tc) = fill(s, Id::Bar);
    close_rect(track, sp.bar, "bar track");
    close_color(tc, sp.track, "bar track colour");
    let (f, _, fc) = fill(s, Id::BarFill);
    close(f.x, sp.bar.x, "bar fill x");
    close(f.y, sp.bar.y, "bar fill y");
    close(f.h, sp.bar.h, "bar fill height");
    close_color(fc, sp.fill, "bar fill colour");

    // percent: right-aligned at SPEC.*.pct.r
    let pct = text(s, Id::Percent);
    assert_eq!(pct.align, Align::Right, "percent is right-aligned");
    close(pct.x, sp.pct_r, "percent right edge");
    close(pct.y, text_top(sp.pct_y, PCT_FS), "percent top");
    close(pct.size, PCT_FS, "percent size");
    assert_eq!(pct.weight, sp.pct_fw, "percent weight");
    close(
        pct.line_height,
        PCT_FS * 1.3,
        "percent line height (.abs line-height 1.3)",
    );
    close_color(pct.color, sp.pct_c, "percent colour");

    // countdown: SPEC.*.cd (working at 11:00, so it is shown)
    let cd = text(s, Id::Countdown);
    let cd_icon = icon(s, Id::Countdown);
    close(cd_icon.x, cd_left(sp, &chip_t.text, &cd.text), "countdown left");
    close(cd_icon.w, sp.cd_fs * 1.05, "countdown icon size (#cd svg 1.05em)");
    match sp.cd_r {
        Some(r) => {
            assert_eq!(cd.align, Align::Right, "panel countdown is right-aligned");
            close(cd.x, r, "countdown right edge");
        }
        None => {
            assert_eq!(cd.align, Align::Left, "mini countdown follows the chip");
            close(cd.x, cd_icon.x + sp.cd_fs * (1.05 + 0.3), "countdown text x");
        }
    }
    close(cd.y, text_top(sp.cd_y, sp.cd_fs), "countdown top");
    close(cd.size, sp.cd_fs, "countdown size");
    assert_eq!(cd.weight, sp.cd_fw, "countdown weight");
    close(cd.line_height, sp.cd_fs * 1.3, "countdown line height");
    close_color(cd.color, sp.cd_c, "countdown colour");

    // title-bar buttons: SPEC.*.pin / gear, CSS .ico, close at left 323
    close_rect(icon(s, Id::Pin), Rect::new(sp.pin, ICON_Y, ICON_D, ICON_D), "pin");
    close_rect(icon(s, Id::Gear), Rect::new(sp.gear, ICON_Y, ICON_D, ICON_D), "gear");
    close_rect(icon(s, Id::Close), Rect::new(323.0, ICON_Y, ICON_D, ICON_D), "close");
}

#[test]
fn mini_rest_layout_matches_spec() {
    let mut w = ready(false);
    assert_eq!(w.view(), View::Mini);
    let s = frame(&mut w, T0);
    check_rest(&s, &MINI);
    // "展开" shares the panel button's screen position: 12 above the fixed bottom edge.
    close_rect(
        s.rect(Id::ExpandButton).expect("expand button"),
        Rect::new(256.0, 128.0, 84.0, 28.0),
        "expand button",
    );
}

#[test]
fn panel_rest_layout_matches_spec() {
    let mut w = ready(true);
    assert_eq!(w.view(), View::Panel);
    let s = frame(&mut w, T0);
    check_rest(&s, &PANEL);
    // "迷你悬窗": 12 above the fixed bottom edge, 84×28.
    close_rect(
        s.rect(Id::MiniButton).expect("mini button"),
        Rect::new(256.0, 432.0, 84.0, 28.0),
        "mini button",
    );
}

#[test]
fn visible_height_per_view() {
    // SPEC.mini.h, SPEC.panel.h, openSettings (height 472)
    let mut w = ready(false);
    close(frame(&mut w, T0).height, 168.0, "mini");
    close(w.height(at(T0)), 168.0, "mini via height()");
    click(&mut w, Id::Gear, T0);
    let s = frame(&mut w, T0 + 0.5);
    assert_eq!(w.view(), View::Settings);
    close(s.height, 472.0, "settings");
    close_color(
        fill(&s, Id::Background).2,
        Color::hex(0xF7F6F3, 1.0),
        "settings background (openSettings)",
    );
    // pin and gear stay where they are in every view (ticket 23)
    close(icon(&s, Id::Pin).x, PANEL.pin, "pin in settings");
    close(icon(&s, Id::Gear).x, PANEL.gear, "gear in settings");

    let mut w = ready(true);
    close(frame(&mut w, T0).height, 472.0, "panel");
}

// ---------- morph ----------

/// Samples the morph from `a` to `b`, started by a click at `T0`, and checks every shared element
/// against power3.inOut interpolation of the SPEC endpoints (`morph`: every tween at 0, 0.5 s).
fn check_morph(expanded: bool, a: &Spec, b: &Spec) {
    let mut w = ready(expanded);
    let s0 = frame(&mut w, T0);
    let chip_text = text(&s0, Id::Chip).text;
    let cd_text = text(&s0, Id::Countdown).text;
    click(&mut w, if expanded { Id::MiniButton } else { Id::ExpandButton }, T0);
    assert_eq!(
        w.view(),
        if expanded { View::Mini } else { View::Panel },
        "view() names the target at once"
    );

    for dt in [0.0, 0.1, 0.25, 0.4, 0.5] {
        let s = frame(&mut w, T0 + dt);
        let e = ease(dt / 0.5);
        let what = |x: &str| format!("{x} at t={dt}");

        close(s.height, lerp(a.h, b.h, e), &what("visible height"));
        let (card, r, _) = fill(&s, Id::Card);
        close_rect(card, lerp_rect(a.card, b.card, e), &what("card"));
        close(r, lerp(a.card_r, b.card_r, e), &what("card radius"));
        // the Renderer pins the visible bottom; in this frame the card keeps the interpolated gap to it
        close(
            s.height - card.bottom(),
            lerp(a.h - a.card.bottom(), b.h - b.card.bottom(), e),
            &what("card gap to bottom"),
        );

        // chip top tweens to y − fs × .875 and font size to fs (morph)
        let chip_top = lerp(a.chip_y - a.chip_fs * 0.875, b.chip_y - b.chip_fs * 0.875, e);
        let cr = fill(&s, Id::Chip).0;
        close(cr.x, lerp(a.chip_x, b.chip_x, e), &what("chip x"));
        close(cr.y, chip_top, &what("chip top"));
        close(
            text(&s, Id::Chip).size,
            lerp(a.chip_fs, b.chip_fs, e),
            &what("chip size"),
        );

        close_rect(image(&s, Id::Coin), lerp_rect(a.coin, b.coin, e), &what("coin"));

        let cur = text(&s, Id::AmountCurrency);
        let cur_x = lerp(a.amt_x, b.amt_x, e);
        let cur_fs = lerp(a.cur.0, b.cur.0, e);
        close(cur.x, cur_x, &what("currency x"));
        close(cur.size, cur_fs, &what("currency size"));
        let int_fs = lerp(a.int.0, b.int.0, e);
        let int_clip = clips(&s, Id::AmountInt)[0];
        close(
            int_clip.x,
            cur_x + fake_width("¥", cur_fs) + lerp(a.cur.2, b.cur.2, e),
            &what("first integer cell x"),
        );
        // amount top = base − int × .82 (morph), and that top is the integer cell top
        close(
            int_clip.y,
            lerp(a.base, b.base, e) - int_fs * 0.82,
            &what("integer cell top"),
        );
        close(text(&s, Id::AmountInt).size, int_fs, &what("integer size"));
        close(
            text(&s, Id::AmountDec).size,
            lerp(a.dec.0, b.dec.0, e),
            &what("decimal size"),
        );

        close_rect(fill(&s, Id::Bar).0, lerp_rect(a.bar, b.bar, e), &what("bar track"));

        let pct = text(&s, Id::Percent);
        close(pct.x, lerp(a.pct_r, b.pct_r, e), &what("percent right edge"));
        close(
            pct.y,
            lerp(text_top(a.pct_y, PCT_FS), text_top(b.pct_y, PCT_FS), e),
            &what("percent top"),
        );

        // countdown: textTarget's `left` interpolates between the two resting lefts
        let cd_x = lerp(cd_left(a, &chip_text, &cd_text), cd_left(b, &chip_text, &cd_text), e);
        close(icon(&s, Id::Countdown).x, cd_x, &what("countdown left"));
        let cd = text(&s, Id::Countdown);
        close(
            cd.y,
            lerp(text_top(a.cd_y, a.cd_fs), text_top(b.cd_y, b.cd_fs), e),
            &what("countdown top"),
        );
        close(cd.size, lerp(a.cd_fs, b.cd_fs, e), &what("countdown size"));

        close(icon(&s, Id::Pin).x, lerp(a.pin, b.pin, e), &what("pin x"));
        close(icon(&s, Id::Gear).x, lerp(a.gear, b.gear, e), &what("gear x"));
    }

    // 0.5 s: exactly the target, bit for bit
    let s = frame(&mut w, T0 + 0.5);
    assert_eq!(s.height, b.h, "height exactly at target");
    assert_eq!(fill(&s, Id::Card).0, b.card, "card exactly at target");
    assert_eq!(fill(&s, Id::Card).1, b.card_r, "card radius exactly at target");
    assert_eq!(image(&s, Id::Coin), b.coin, "coin exactly at target");
    assert_eq!(fill(&s, Id::Bar).0, b.bar, "bar exactly at target");
    check_rest(&s, b);
}

#[test]
fn expand_follows_power3_in_out() {
    check_morph(false, &MINI, &PANEL);
}

#[test]
fn collapse_follows_power3_in_out() {
    check_morph(true, &PANEL, &MINI);
}

#[test]
fn percent_and_countdown_weight_switch_at_quarter_second() {
    // morph: .set(pct/cd, { fontWeight }, d / 2)
    for (expanded, a, b) in [(false, &MINI, &PANEL), (true, &PANEL, &MINI)] {
        let mut w = ready(expanded);
        click(&mut w, if expanded { Id::MiniButton } else { Id::ExpandButton }, T0);
        let before = frame(&mut w, T0 + 0.249);
        assert_eq!(text(&before, Id::Percent).weight, a.pct_fw, "percent before 0.25 s");
        assert_eq!(text(&before, Id::Countdown).weight, a.cd_fw, "countdown before 0.25 s");
        let after = frame(&mut w, T0 + 0.25);
        assert_eq!(text(&after, Id::Percent).weight, b.pct_fw, "percent from 0.25 s");
        assert_eq!(text(&after, Id::Countdown).weight, b.cd_fw, "countdown from 0.25 s");
    }
}

#[test]
fn toggle_clicks_during_morph_are_ignored() {
    // go(): `if (busy || view === to || view === "settings") return`; busy clears on complete (0.5 s)
    let mut w = ready(false);
    let expand = centre(&frame(&mut w, T0), Id::ExpandButton);
    let mini = (256.0 + 42.0, 426.0 + 14.0); // SPEC panel position of "迷你悬窗"
    click(&mut w, Id::ExpandButton, T0);
    for dt in [0.05, 0.2, 0.3, 0.45] {
        let s = frame(&mut w, T0 + dt);
        let (mx, my) = s
            .rect(Id::MiniButton)
            .map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0))
            .unwrap_or(mini);
        click_at(&mut w, mx, my, T0 + dt);
        click_at(&mut w, expand.0, expand.1, T0 + dt);
        let (gx, gy) = centre(&s, Id::Gear);
        click_at(&mut w, gx, gy, T0 + dt);
        assert_eq!(w.view(), View::Panel, "still heading to panel at t={dt}");
    }
    let s = frame(&mut w, T0 + 0.5);
    close(s.height, 472.0, "expansion finished undisturbed");
    check_rest(&s, &PANEL);

    // accepted again from 0.5 s
    click(&mut w, Id::MiniButton, T0 + 0.5);
    assert_eq!(w.view(), View::Mini, "accepted after 0.5 s");
    close(frame(&mut w, T0 + 1.0).height, 168.0, "collapsed");
}

#[test]
fn settings_open_and_close_ignore_repeats_while_running() {
    // openSettings/closeSettings: `if (busy) return`; busy clears at DUR
    let mut w = ready(true);
    click(&mut w, Id::Gear, T0);
    click(&mut w, Id::Gear, T0 + 0.2);
    assert_eq!(w.view(), View::Settings);
    close(frame(&mut w, T0 + 0.5).height, 472.0, "settings open");
    click(&mut w, Id::CancelButton, T0 + 0.5);
    click(&mut w, Id::Gear, T0 + 0.7);
    assert_eq!(w.view(), View::Panel, "re-opening during the close is ignored");
}

// ---------- window region ----------

#[test]
fn region_set_at_mini_rest_on_start() {
    // spec: region cut to the mini height while mini is at rest; Widget::new queues it
    let mut w = widget(false);
    assert_eq!(regions(&w.take_ops()), vec![Some(168.0)]);
    let mut w = widget(true);
    assert!(
        regions(&w.take_ops()).iter().all(|r| r.is_none()),
        "no region in the panel view"
    );
}

#[test]
fn region_cleared_before_expanding_and_set_after_collapsing() {
    let mut w = ready(false);
    click(&mut w, Id::ExpandButton, T0);
    assert_eq!(regions(&w.take_ops()), vec![None], "cleared as the expansion starts");
    for dt in [0.1, 0.25, 0.5, 1.0] {
        frame(&mut w, T0 + dt);
        assert!(
            regions(&w.take_ops()).is_empty(),
            "nothing more while expanding/at panel rest, t={dt}"
        );
    }

    let t1 = T0 + 1.0;
    click(&mut w, Id::MiniButton, t1);
    for dt in [0.0, 0.1, 0.25, 0.49] {
        frame(&mut w, t1 + dt);
        assert!(regions(&w.take_ops()).is_empty(), "no region while collapsing, t={dt}");
    }
    frame(&mut w, t1 + 0.5);
    assert_eq!(regions(&w.take_ops()), vec![Some(168.0)], "set when the collapse ends");
}

#[test]
fn region_follows_settings_opened_from_mini() {
    // settings is 472 tall, so opening it from mini is an expansion and closing it a collapse
    let mut w = ready(false);
    click(&mut w, Id::Gear, T0);
    assert_eq!(regions(&w.take_ops()), vec![None], "cleared as settings opens");
    frame(&mut w, T0 + 0.5);
    assert!(regions(&w.take_ops()).is_empty());
    click(&mut w, Id::CancelButton, T0 + 0.5);
    frame(&mut w, T0 + 0.9);
    assert!(regions(&w.take_ops()).is_empty(), "not before the close ends");
    frame(&mut w, T0 + 1.0);
    assert_eq!(regions(&w.take_ops()), vec![Some(168.0)], "set when back at mini rest");
}

// ---------- settings navigation ----------

fn settings_round_trip(expanded: bool, closer: Id) {
    let (origin, sp) = if expanded {
        (View::Panel, &PANEL)
    } else {
        (View::Mini, &MINI)
    };
    let mut w = ready(expanded);
    click(&mut w, Id::Gear, T0);
    assert_eq!(w.view(), View::Settings, "gear opens settings");
    close(frame(&mut w, T0 + 0.5).height, 472.0, "settings height");

    click(&mut w, closer, T0 + 0.5);
    assert_eq!(w.view(), origin, "{closer:?} returns to the view settings came from");
    let s = frame(&mut w, T0 + 1.0);
    close(s.height, sp.h, "origin height after closing");
    close(icon(&s, Id::Pin).x, sp.pin, "pin back in place");
    close(icon(&s, Id::Gear).x, sp.gear, "gear back in place");
}

#[test]
fn settings_from_mini_returns_to_mini() {
    for closer in [Id::SaveButton, Id::CancelButton, Id::Gear] {
        settings_round_trip(false, closer);
    }
}

#[test]
fn settings_from_panel_returns_to_panel() {
    for closer in [Id::SaveButton, Id::CancelButton, Id::Gear] {
        settings_round_trip(true, closer);
    }
}

#[test]
fn expand_does_nothing_while_settings_is_open() {
    // go(): returns when view === "settings"
    let mut w = ready(false);
    let (x, y) = centre(&frame(&mut w, T0), Id::ExpandButton);
    click(&mut w, Id::Gear, T0);
    frame(&mut w, T0 + 0.5);
    click_at(&mut w, x, y, T0 + 0.5);
    let s = frame(&mut w, T0 + 1.0);
    assert_eq!(w.view(), View::Settings);
    close(s.height, 472.0, "still settings");
}

#[test]
fn mini_button_does_nothing_while_settings_is_open() {
    let mut w = ready(true);
    click(&mut w, Id::Gear, T0);
    let s = frame(&mut w, T0 + 0.5);
    // the settings page (z-index 6) covers "迷你悬窗"; press the parts of it save/cancel do not cover
    let mini = Rect::new(256.0, 432.0, 84.0, 28.0);
    let save = s
        .rect(Id::SaveButton)
        .unwrap_or_else(|| text_box(&text(&s, Id::SaveButton)));
    let cancel = s
        .rect(Id::CancelButton)
        .unwrap_or_else(|| text_box(&text(&s, Id::CancelButton)));
    let mut t = T0 + 0.5;
    for x in (mini.x as i32..mini.right() as i32).step_by(4) {
        for y in [mini.y + 2.0, mini.y + mini.h / 2.0, mini.bottom() - 2.0] {
            let x = x as f32 + 0.5;
            if !save.contains(x, y) && !cancel.contains(x, y) {
                click_at(&mut w, x, y, t);
                t += 0.01;
            }
        }
    }
    let s = frame(&mut w, t + 0.5);
    assert_eq!(w.view(), View::Settings);
    close(s.height, 472.0, "still settings");
}

// ---------- hit-testing ----------

#[test]
fn expand_button_hits() {
    let mut w = ready(false);
    click(&mut w, Id::ExpandButton, T0);
    assert_eq!(w.view(), View::Panel);
}

#[test]
fn mini_button_hits() {
    let mut w = ready(true);
    click(&mut w, Id::MiniButton, T0);
    assert_eq!(w.view(), View::Mini);
}

#[test]
fn gear_hits() {
    for expanded in [false, true] {
        let mut w = ready(expanded);
        click(&mut w, Id::Gear, T0);
        assert_eq!(w.view(), View::Settings, "gear, expanded={expanded}");
    }
}

#[test]
fn pin_hits_and_flips_topmost() {
    for expanded in [false, true] {
        let mut w = ready(expanded);
        click(&mut w, Id::Pin, T0);
        let ops = w.take_ops();
        assert!(
            ops.contains(&WindowOp::SetTopmost(false)),
            "pin unpins (default topmost): {ops:?}"
        );
        assert!(
            ops.iter()
                .any(|op| matches!(op, WindowOp::SaveSettings(s) if !s.topmost)),
            "and saves it: {ops:?}"
        );
        assert!(!w.settings().topmost);
    }
}

#[test]
fn close_hits_and_hides() {
    for expanded in [false, true] {
        let mut w = ready(expanded);
        click(&mut w, Id::Close, T0);
        assert!(w.take_ops().contains(&WindowOp::Hide));
    }
}

#[test]
fn press_and_release_on_different_spots_does_nothing() {
    let mut w = ready(false);
    let s = frame(&mut w, T0);
    let (x, y) = centre(&s, Id::ExpandButton);
    w.pointer(Pointer::Down, x, y, at(T0));
    w.pointer(Pointer::Up, 180.0, 100.0, at(T0));
    assert_eq!(w.view(), View::Mini);
    assert!(regions(&w.take_ops()).is_empty());
}

#[test]
fn title_bar_drag_area() {
    // .title: 360×56; buttons pin, gear and close are not drag area
    for expanded in [false, true] {
        let mut w = ready(expanded);
        let s = frame(&mut w, T0);
        let now = at(T0);
        for (x, y) in [(5.0, 5.0), (36.0, 28.0), (150.0, 28.0), (355.0, 52.0)] {
            assert!(w.is_drag_area(x, y, now), "({x}, {y}) drags, expanded={expanded}");
        }
        for id in [Id::Pin, Id::Gear, Id::Close] {
            let (x, y) = centre(&s, id);
            assert!(!w.is_drag_area(x, y, now), "{id:?} is a button, expanded={expanded}");
        }
        assert!(!w.is_drag_area(180.0, 60.0, now), "below the title bar");
        assert!(!w.is_drag_area(180.0, 100.0, now), "card");
    }
    // the gap between the pin's and the gear's 27×27 boxes drags, in both views
    for expanded in [false, true] {
        assert!(ready(expanded).is_drag_area(273.5, 28.0, at(T0)));
    }
}
