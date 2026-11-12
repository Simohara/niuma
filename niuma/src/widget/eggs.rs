//! The two easter eggs (ticket 24), ported from `spike/proto-eggs/index.html`: the wish reached (its
//! variant B) and the end of work (its variant B). Each is a pure function of the seconds since its
//! trigger, plays once, and takes no input away from anything.

use super::{List, Now, View, Widget, ease, mix, scaled};
use crate::salary::{Snapshot, WorkState};
use crate::scene::{Color, Id, Image, Kind, Rect};

/// A pop: scale 1 → peak on power2.out, back to 1 on back.out(3).
const POP: (f64, f64) = (0.12, 0.4);
const FLAG_PEAK: f32 = 1.3;
const CHIP_PEAK: f32 = 1.18;
/// Mini view, wish reached: the coin pops twice to this, the second pop this long after the first.
const COIN_POPS: (f32, f64) = (1.2, 0.4);
/// The wish's small coins, tossed up from the flag: speed right and down in DIPs a second, size, delay.
const TOSSED: [(f32, f32, f32, f64); 6] = [
    (-70.0, -150.0, 9.0, 0.0),
    (-45.0, -190.0, 11.0, 0.03),
    (-22.0, -160.0, 8.0, 0.06),
    (-5.0, -205.0, 10.0, 0.01),
    (16.0, -170.0, 9.0, 0.05),
    (-58.0, -110.0, 8.0, 0.08),
];
/// They fall back at this many DIPs a second squared, live this long, and fade on power1.in from `.0` for `.1`.
const GRAVITY: f32 = 420.0;
const TOSS: f64 = 0.8;
const TOSS_FADE: (f64, f64) = (0.45, 0.35);
/// The line under the bar changes its text: the old one leaves upwards over `.0` on power2.in, the new
/// one starts at `.1` and arrives from below over `.2` on power2.out; both move `.3` DIPs.
const ROLL: (f64, f64, f64, f32) = (0.14, 0.12, 0.22, 5.0);
/// Mini view: each pop of the coin sends out a ring, from the coin's size to this many times, this long.
const RING: (f32, f64) = (1.7, 0.5);
/// The longer of the wish's two versions: the mini view's second pop.
const WISH_END: f64 = COIN_POPS.1 + POP.0 + POP.1;
/// The falling coins: centre x from the card's left edge, size, delay. The panel's card is 320 wide,
/// the mini view's 360. They land clear of the text along the bottom: between the two hour counts in
/// the panel, between the status chip and the toggle in the mini view.
const PANEL_COINS: [(f32, f32, f64); 6] = [
    (70.0, 14.0, 0.1),
    (104.0, 18.0, 0.42),
    (138.0, 12.0, 0.0),
    (176.0, 16.0, 0.3),
    (214.0, 13.0, 0.52),
    (250.0, 17.0, 0.18),
];
const MINI_COINS: [(f32, f32, f64); 4] = [
    (104.0, 14.0, 0.05),
    (148.0, 17.0, 0.35),
    (196.0, 12.0, 0.5),
    (238.0, 15.0, 0.2),
];
/// A coin falls this long on power2.in, then hops this high for this long, fading over the hop's last 60%.
const FALL: f64 = 0.55;
const HOP: (f32, f64) = (14.0, 0.38);
/// The last coin's delay, its fall and its hop, rounded up.
const OFF_END: f64 = 1.5;
/// A trigger only counts when the model saw the second before it: no catching up after sleep.
const MAX_GAP: f64 = 5.0;

pub(super) fn pop(t: f64, peak: f32) -> f32 {
    if t <= 0.0 {
        1.0
    } else if t < POP.0 {
        mix(1.0, peak, ease("power2.out").at(t / POP.0) as f32)
    } else {
        mix(peak, 1.0, ease("back.out(3)").at(((t - POP.0) / POP.1).min(1.0)) as f32)
    }
}

pub(super) struct Eggs {
    /// Each egg's start in monotonic seconds, and whether it plays the panel's version.
    pub wish: (f64, bool),
    off: (f64, bool),
    /// True from a trigger until the tick that finds both eggs over, so the frame after that tick still
    /// draws the resting look.
    pub live: bool,
    /// The window is hidden to the tray: nothing starts.
    pub hidden: bool,
    /// The egg the next double click on the ox replays.
    next_off: bool,
}

impl Eggs {
    pub fn new() -> Eggs {
        Eggs {
            wish: (f64::NEG_INFINITY, false),
            off: (f64::NEG_INFINITY, false),
            live: false,
            hidden: false,
            next_off: false,
        }
    }
}

impl Widget {
    /// A new wall-clock second has been computed; `before` is the snapshot of the last one.
    pub(super) fn egg_triggers(&mut self, before: &Snapshot, now: Now) {
        let s = self.snapshot;
        if self.eggs.hidden || s.now.date != before.now.date || s.now.secs - before.now.secs > MAX_GAP {
            return;
        }
        if s.goal_reached && !before.goal_reached && !self.wish_unset() {
            self.play(false, now.mono);
        }
        if s.state == WorkState::AfterWork && before.state == WorkState::Working {
            self.play(true, now.mono);
        }
    }

    /// Starts an egg at `mono`, which may lie ahead: until then everything rests.
    pub(super) fn play(&mut self, off: bool, mono: f64) {
        let start = (mono, self.money_view() == View::Panel);
        if off {
            self.eggs.off = start;
        } else {
            self.eggs.wish = start;
        }
        self.eggs.live = true;
    }

    /// Called by every tick: clears `live` once both eggs are over.
    pub(super) fn egg_tick(&mut self, mono: f64) {
        self.eggs.live = mono < self.eggs.wish.0 + WISH_END || mono < self.eggs.off.0 + OFF_END;
    }

    /// The window went to the tray or came back. A running egg is dropped, not resumed.
    pub(super) fn egg_hidden(&mut self, hidden: bool) {
        self.eggs.hidden = hidden;
        if hidden {
            (self.eggs.wish.0, self.eggs.off.0) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        }
    }

    /// A double click in scene coordinates. On the ox in the title bar it replays an egg, the two taking
    /// turns; without a wish to show, always the end of work.
    pub fn double_click(&mut self, x: f32, y: f32, now: Now) {
        if super::APP_ICON.contains(x, y) && self.guide.is_none() {
            let off = self.eggs.next_off || self.wish_unset();
            self.eggs.next_off = !off;
            self.play(off, now.mono);
        }
    }

    /// Scale of the status chip: it pops when work ends.
    pub(super) fn chip_pop(&self, mono: f64) -> f32 {
        pop(mono - self.eggs.off.0, CHIP_PEAK)
    }

    /// Scale of the coin on top of its own flash: in the mini view it pops twice when the wish is reached.
    pub(super) fn coin_pops(&self, mono: f64) -> f32 {
        let (start, panel) = self.eggs.wish;
        let t = mono - start;
        if panel {
            1.0
        } else {
            pop(if t < COIN_POPS.1 { t } else { t - COIN_POPS.1 }, COIN_POPS.0)
        }
    }

    /// Panel, while the line under the wish's bar changes: how far the old text has left and the new one
    /// has arrived, each 0 to 1, and the distance they move.
    pub(super) fn wish_roll(&self, mono: f64) -> Option<(f32, f32, f32)> {
        let (start, panel) = self.eggs.wish;
        let t = mono - start;
        let run = |name, at: f64, length: f64| ease(name).at(((t - at) / length).clamp(0.0, 1.0)) as f32;
        (panel && t < ROLL.1 + ROLL.2)
            .then(|| (run("power2.in", 0.0, ROLL.0), run("power2.out", ROLL.1, ROLL.2), ROLL.3))
    }

    /// Mini view: the ring of the coin's current pop, as its scale and opacity.
    pub(super) fn coin_ring(&self, mono: f64) -> Option<(f32, f32)> {
        let (start, panel) = self.eggs.wish;
        let t = mono - start;
        let t = if t < COIN_POPS.1 { t } else { t - COIN_POPS.1 };
        (!panel && (0.0..RING.1).contains(&t)).then(|| {
            let e = ease("power2.out").at(t / RING.1) as f32;
            (mix(1.0, RING.0, e), 0.8 * (1.0 - e))
        })
    }

    /// The wish's flag, popping, and the small coins tossed up from its centre.
    pub(super) fn flag(&self, list: &mut List, rect: Rect, color: Color, mono: f64) {
        let (start, panel) = self.eggs.wish;
        let t = if panel { mono - start } else { f64::INFINITY };
        list.push(
            Id::WishFlag,
            Kind::Icon {
                icon: crate::scene::Icon::Flag,
                rect: scaled(rect, pop(t, FLAG_PEAK)),
                color,
                rotation: 0.0,
            },
        );
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        for (vx, vy, size, delay) in TOSSED {
            let t = t - delay;
            if !(0.0..TOSS).contains(&t) {
                continue;
            }
            let opacity = 1.0 - ease("power1.in").at(((t - TOSS_FADE.0) / TOSS_FADE.1).clamp(0.0, 1.0)) as f32;
            let s = t as f32;
            list.push(
                Id::WishSpark,
                Kind::Image {
                    image: Image::Coin,
                    rect: Rect::new(
                        x + vx * s - size / 2.0,
                        y + vy * s + GRAVITY * s * s / 2.0 - size / 2.0,
                        size,
                        size,
                    ),
                    opacity,
                },
            );
        }
    }

    /// The end of work: small coins drop from the card's top edge onto its bottom edge, hop once and fade.
    /// Clipped to the card for as long as the egg runs, so the clip structure holds still meanwhile.
    pub(super) fn falling_coins(&self, list: &mut List, card: Rect, radius: f32, mono: f64) {
        let (start, panel) = self.eggs.off;
        let t = mono - start;
        if !(0.0..OFF_END).contains(&t) {
            return;
        }
        list.push(Id::EggCoin, Kind::PushClip { rect: card, radius });
        let (coins, width): (&[_], f32) = if panel {
            (&PANEL_COINS, 320.0)
        } else {
            (&MINI_COINS, 360.0)
        };
        for &(x, size, delay) in coins {
            let t = t - delay;
            let run = |name, at: f64, length: f64| ease(name).at(((t - at) / length).clamp(0.0, 1.0)) as f32;
            let opacity = 1.0 - run("power1.in", FALL + HOP.1 * 0.4, HOP.1 * 0.6);
            if t < 0.0 || opacity <= 0.0 {
                continue;
            }
            let floor = card.h - size / 2.0 - 2.0;
            let y = if t < FALL {
                mix(-size, floor, run("power2.in", 0.0, FALL))
            } else {
                floor - HOP.0 * (std::f64::consts::PI * ((t - FALL) / HOP.1).min(1.0)).sin() as f32
            };
            list.push(
                Id::EggCoin,
                Kind::Image {
                    image: Image::Coin,
                    rect: Rect::new(
                        card.x + x * card.w / width - size / 2.0,
                        card.y + y - size / 2.0,
                        size,
                        size,
                    ),
                    opacity,
                },
            );
        }
        list.push(Id::EggCoin, Kind::PopClip);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::salary::{DateTime, Settings, hm};
    use crate::scene::{Font, Id, Kind, Scene, TextMeasure};
    use crate::widget::{Now, Pointer, TrayCommand, View, Widget};

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    /// Tuesday, `mono` seconds after 17:59:58: work ends at 18:00:00, mono 2.
    fn at(mono: f64) -> Now {
        Now {
            wall: DateTime::new(2026, 11, 10, 17, 59, 58.0 + mono),
            mono,
        }
    }

    fn settings(is_expanded: bool) -> Settings {
        Settings {
            goal_name: "轻舟".into(),
            goal_amount: 2500.0,
            goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            lunch_enabled: false,
            is_expanded,
            // Already said "off" today, so the question at the end of work stays away from these tests.
            answered_off: Some(crate::salary::Date::new(2026, 11, 10)),
            ..Settings::default()
        }
    }

    /// Ticks through every 0.1 s of `from..=to`.
    fn run(w: &mut Widget, from: f64, to: f64) {
        let mut step = (from * 10.0).round() as i32;
        while f64::from(step) / 10.0 <= to {
            w.tick(at(f64::from(step) / 10.0));
            step += 1;
        }
    }

    fn coins(s: &Scene) -> usize {
        s.find(Id::EggCoin)
            .filter(|i| matches!(i.kind, Kind::Image { .. }))
            .count()
    }

    #[test]
    fn the_end_of_work_plays_once_at_full_rate_and_then_the_frames_stop() {
        for (expanded, most) in [(false, 4), (true, 6)] {
            let mut w = Widget::new(settings(expanded), Box::new(Half), at(0.0));
            run(&mut w, 0.0, 1.9);
            assert_eq!(coins(&w.scene(at(1.9))), 0);
            let resting = w.scene(at(1.9)).rect(Id::Chip).unwrap();
            // Still working: only the money and the breath move, at the low rate.
            assert!(w.ambient(at(1.9)));

            run(&mut w, 2.0, 2.6);
            assert!(w.animating(at(2.6)) && !w.ambient(at(2.6)));
            let s = w.scene(at(2.6));
            assert!((1..=most).contains(&coins(&s)), "{}", coins(&s));
            // Every coin stays inside the card's clip, which is there for the whole run.
            let card = s.rect(Id::Card).unwrap();
            assert!(matches!(s.find(Id::EggCoin).next().map(|i| &i.kind),
                Some(Kind::PushClip { rect, .. }) if *rect == card));
            // The chip says "已下班" and pops about its centre: 0.12 s in it is at its 1.18 peak.
            let popped = w.scene(at(2.12)).rect(Id::Chip).unwrap();
            let chip = w.scene(at(3.5)).rect(Id::Chip).unwrap();
            assert!((popped.h - chip.h * 1.18).abs() < 1e-4);
            assert!((popped.y + popped.h / 2.0 - chip.y - chip.h / 2.0).abs() < 1e-4);
            assert_eq!(chip.h, resting.h);

            // 1.5 s after the trigger it is over: the tick that finds that out still gets its frame.
            run(&mut w, 2.7, 3.4);
            assert!(w.animating(at(3.4)));
            w.tick(at(3.5));
            assert_eq!(w.scene(at(3.5)).find(Id::EggCoin).count(), 0);
            assert!(!w.animating(at(3.5)) && !w.ambient(at(3.5)));
            // It never comes back.
            run(&mut w, 3.6, 8.0);
            assert_eq!(w.scene(at(8.0)).find(Id::EggCoin).count(), 0);
            assert!(!w.animating(at(8.0)));
        }
    }

    /// 259200 a month over 24 days of 10 hours is 0.3 a second: 17:59:58 has earned 9719.4, and the
    /// wish of 9719.5 is reached by the settle of 17:59:59, mono 1.
    fn wishing(is_expanded: bool) -> Settings {
        Settings {
            goal_started_at: Some(DateTime::new(2026, 11, 10, 9, 0, 0.0)),
            monthly_salary: 259200.0,
            pay_days_per_month: 24.0,
            goal_amount: 9719.5,
            work_end: hm(19, 0),
            ..settings(is_expanded)
        }
    }

    #[test]
    fn the_wish_reached_pops_the_flag_and_tosses_coins_in_the_panel_and_the_coin_twice_in_the_mini_view() {
        let mut w = Widget::new(wishing(true), Box::new(Half), at(0.0));
        run(&mut w, 0.0, 0.9);
        let flag = w.scene(at(0.9)).rect(Id::WishFlag).unwrap();
        assert_eq!(w.scene(at(0.9)).find(Id::WishSpark).count(), 0);
        run(&mut w, 1.0, 1.2);
        // 0.12 s in: the flag at its 1.3 peak; all six coins are in the air by 0.2 s.
        let popped = w.scene(at(1.12)).rect(Id::WishFlag).unwrap();
        assert!((popped.w - flag.w * 1.3).abs() < 1e-4);
        assert_eq!(w.scene(at(1.2)).find(Id::WishSpark).count(), 6);
        assert!(!w.ambient(at(1.2)));
        assert!(w.scene(at(1.2)).items.iter().any(|i| matches!(&i.kind,
            Kind::Text { text, .. } if text == "饼居然吃上了")));
        // Over by 0.92 s; the money keeps running at the low rate.
        run(&mut w, 1.3, 2.0);
        let s = w.scene(at(2.0));
        assert_eq!((s.rect(Id::WishFlag), s.find(Id::WishSpark).count()), (Some(flag), 0));
        assert!(w.ambient(at(2.0)));
        // Once only.
        run(&mut w, 2.1, 6.0);
        assert_eq!(w.scene(at(6.0)).find(Id::WishSpark).count(), 0);

        // Mini: no wish row, so the coin pops to 1.2 at 0.12 s and again at 0.52 s.
        let mut w = Widget::new(wishing(false), Box::new(Half), at(0.0));
        run(&mut w, 0.0, 1.0);
        for t in [1.12, 1.52] {
            assert!(
                (w.scene(at(t)).rect(Id::Coin).unwrap().w - 28.0 * 1.2).abs() < 1e-3,
                "{t}"
            );
        }
        assert_eq!(w.scene(at(1.95)).rect(Id::Coin).unwrap().w, 28.0);
        assert_eq!(w.scene(at(1.2)).find(Id::WishSpark).count(), 0);
    }

    #[test]
    fn nothing_plays_in_the_tray_or_after_it_and_a_gap_in_time_is_not_caught_up() {
        // Hidden across the end of work, then shown again.
        let mut w = Widget::new(settings(true), Box::new(Half), at(0.0));
        w.pointer(Pointer::Down, 331.0, 27.0, at(1.0));
        w.pointer(Pointer::Up, 331.0, 27.0, at(1.0));
        run(&mut w, 1.0, 3.0);
        assert!(!w.animating(at(3.0)));
        w.tray(TrayCommand::Show, at(3.0));
        run(&mut w, 3.1, 5.0);
        assert_eq!(w.scene(at(5.0)).find(Id::EggCoin).count(), 0);
        assert!(!w.animating(at(5.0)));

        // Hiding stops a running egg for good.
        let mut w = Widget::new(settings(true), Box::new(Half), at(0.0));
        run(&mut w, 0.0, 2.3);
        assert!(coins(&w.scene(at(2.3))) > 0);
        w.hide();
        w.tray(TrayCommand::Show, at(2.4));
        w.tick(at(2.4));
        assert_eq!(w.scene(at(2.4)).find(Id::EggCoin).count(), 0);

        // The machine slept through the end of work.
        let mut w = Widget::new(settings(true), Box::new(Half), at(0.0));
        w.tick(at(600.0));
        assert_eq!(w.scene(at(600.3)).find(Id::EggCoin).count(), 0);
    }

    #[test]
    fn clicks_land_while_an_egg_plays_and_a_double_click_on_the_ox_replays_them_in_turn() {
        let mut w = Widget::new(settings(true), Box::new(Half), at(0.0));
        run(&mut w, 0.0, 2.3);
        w.pointer(Pointer::Down, 298.0, 446.0, at(2.3));
        w.pointer(Pointer::Up, 298.0, 446.0, at(2.3));
        assert_eq!(w.view(), View::Mini);
        run(&mut w, 2.4, 6.0);
        assert!(!w.animating(at(6.0)));

        // Beside the ox nothing happens; on it, first the wish (mini: the coin), then the end of work.
        w.double_click(100.0, 28.0, at(6.0));
        assert!(!w.animating(at(6.0)));
        w.double_click(36.0, 28.0, at(6.0));
        assert!(w.animating(at(6.0)) && !w.ambient(at(6.0)));
        assert!(w.scene(at(6.12)).rect(Id::Coin).unwrap().w > 33.0);
        assert_eq!(coins(&w.scene(at(6.5))), 0);
        run(&mut w, 6.1, 7.0);
        assert!(!w.animating(at(7.0)));
        w.double_click(36.0, 28.0, at(7.0));
        assert!(coins(&w.scene(at(7.6))) > 0);
        run(&mut w, 7.1, 8.5);
        assert!(!w.animating(at(8.5)));
    }
}
