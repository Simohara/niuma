//! The money in motion: the once-a-second tween of the shown amount, the panel's odometer digits (the
//! prototype's `Odo`), and the coin flash on every whole yuan (`coinFlash`).

use super::{List, Now, View, WHITE, Widget, ease, mix};
use crate::scene::{Color, Id, Image, Kind, Rect};

/// The shown amount follows each settle for this long, on power1.out.
const TWEEN: f64 = 0.9;
/// One odometer step, on power2.out.
const ROLL: f64 = 0.3;
/// The longest flash layer, the ring.
const FLASH: f64 = 0.6;

/// Exact at both ends, so a finished tween rests on its target, and never outside them: rounding must
/// not carry an amount resting just under a whole yuan across it, or the coin would flash.
fn mix64(a: f64, b: f64, e: f64) -> f64 {
    (a * (1.0 - e) + b * e).clamp(a.min(b), a.max(b))
}

/// The shown amount's tween: its start in monotonic seconds, and the values it runs between.
#[derive(Clone, Copy)]
pub(super) struct Tween {
    pub start: f64,
    pub from: f64,
    pub to: f64,
}

impl Tween {
    fn at(&self, mono: f64) -> f64 {
        let progress = ((mono - self.start) / TWEEN).clamp(0.0, 1.0);
        mix64(self.from, self.to, ease("power1.out").at(progress))
    }
}

/// One digit's 0-9-0 strip: its position in digits, rolling from `from` to `to` since `start`.
/// `to` only ever grows; the digit shown is the position modulo 10.
#[derive(Clone, Copy)]
struct Strip {
    from: f64,
    to: f64,
    start: f64,
}

impl Strip {
    fn at(&self, mono: f64) -> f64 {
        let progress = ((mono - self.start) / ROLL).clamp(0.0, 1.0);
        mix64(self.from, self.to, ease("power2.out").at(progress))
    }
}

/// A number as digit strips, least significant first.
pub(super) struct Odometer {
    decimals: usize,
    strips: Vec<Strip>,
}

impl Odometer {
    pub fn new(decimals: usize) -> Odometer {
        Odometer {
            decimals,
            strips: Vec::new(),
        }
    }

    /// Shows `value` from `mono` on. With `roll`, a digit that changed rolls forward to its new value;
    /// otherwise, and on places that change more than 10 times a second at `rate` a second (they would
    /// only blur), it jumps. Returns whether a roll started.
    fn set(&mut self, value: f64, roll: bool, rate: f64, mono: f64) -> bool {
        // Saturates, and takes NaN to 0.
        let mut left = (value * 10f64.powi(self.decimals as i32)).round() as u64;
        // A new leading digit rebuilds the strips, as the prototype does: 99 → 100 must not pass through 199.
        if left.to_string().len().max(self.decimals + 1) != self.strips.len() {
            self.strips.clear();
        }
        let (mut k, mut place, mut started) = (0, 0.1f64.powi(self.decimals as i32), false);
        while k <= self.decimals || left > 0 {
            let digit = (left % 10) as f64;
            let rest = Strip {
                from: digit,
                to: digit,
                start: mono,
            };
            match self.strips.get_mut(k) {
                None => self.strips.push(rest),
                Some(strip) if !roll || rate > place * 10.0 => *strip = rest,
                Some(strip) => {
                    let shown = strip.to.rem_euclid(10.0);
                    if digit != shown {
                        // Always forward: 9 → 0 is one step down the strip, onto its trailing 0.
                        *strip = Strip {
                            from: strip.at(mono),
                            to: strip.to + (digit - shown).rem_euclid(10.0),
                            start: mono,
                        };
                        started = true;
                    }
                }
            }
            (left, k, place) = (left / 10, k + 1, place * 10.0);
        }
        self.strips.truncate(k);
        started
    }

    /// Strip positions at `mono`, most significant first: the integer digits, then the decimals.
    pub fn positions(&self, mono: f64) -> (Vec<f64>, Vec<f64>) {
        let mut all: Vec<f64> = self.strips.iter().rev().map(|s| s.at(mono)).collect();
        let decimals = all.split_off(all.len().saturating_sub(self.decimals));
        (all, decimals)
    }
}

/// `r` scaled about its centre.
fn scaled(r: Rect, scale: f32) -> Rect {
    Rect::new(
        r.x + r.w * (1.0 - scale) / 2.0,
        r.y + r.h * (1.0 - scale) / 2.0,
        r.w * scale,
        r.h * scale,
    )
}

impl Widget {
    /// The view the money is shown in: the one under the settings page while that is open.
    pub(super) fn money_view(&self) -> View {
        if self.view == View::Settings {
            self.origin
        } else {
            self.view
        }
    }

    /// Today's amount as shown at `mono`.
    pub(super) fn shown(&self, mono: f64) -> f64 {
        self.tween.at(mono)
    }

    /// The first tick of a wall-clock second: the shown amount starts towards the newly computed one.
    /// Backdated to the start of that second, so a late tick does not stretch the tween.
    pub(super) fn settle(&mut self, now: Now) {
        let (shown, to) = (self.shown(now.mono), self.snapshot.earned_today);
        self.tween = Tween {
            start: now.mono - now.wall.secs.fract(),
            // A lower amount (a new day) is simply there.
            from: if to > shown { shown } else { to },
            to,
        };
        if to > shown {
            self.moving_until = self.moving_until.max(self.tween.start + TWEEN);
        }
    }

    /// Brings the digits and the coin up to the amount shown at `now`.
    pub(super) fn advance(&mut self, now: Now) {
        let shown = self.shown(now.mono);
        let panel = self.money_view() == View::Panel;
        let whole = shown.floor();
        if whole > self.whole {
            self.flash = (now.mono, panel);
            self.moving_until = self.moving_until.max(now.mono + FLASH);
        }
        self.whole = whole;
        // What one settle adds is what the money makes in a second.
        let rate = self.tween.to - self.tween.from;
        let month = self.snapshot.month_total - self.snapshot.earned_today + shown;
        // The guide counts the month total up from zero: those digits jump, they do not roll.
        let counted = self.guide_month(month, now.mono);
        let rolling = self.today.set(shown, panel, rate, now.mono)
            | self
                .month
                .set(counted.unwrap_or(month), panel && counted.is_none(), rate, now.mono);
        if rolling {
            self.moving_until = self.moving_until.max(now.mono + ROLL);
        }
    }

    /// The coin, and over it the layers of a running flash. Mini: a pop to 1.1 and back. Panel: a pop
    /// to 1.15, a highlight sweeping across and a ring growing out, all riding on the popping coin.
    pub(super) fn coin(&self, list: &mut List, rest: Rect, mono: f64) {
        let (start, panel) = self.flash;
        let t = mono - start;
        let run = |name, at: f64, length: f64| ease(name).at(((t - at) / length).clamp(0.0, 1.0)) as f32;
        let peak = if panel { 1.15 } else { 1.1 };
        let scale = if t < 0.15 {
            mix(1.0, peak, run("power2.out", 0.0, 0.15))
        } else {
            mix(peak, 1.0, run("back.out(3)", 0.15, 0.35))
        };
        let coin = scaled(rest, scale * self.coin_pops(mono) * self.guide_coin(mono));
        // Unpaid work: the coin is grey and tilted, and comes in with the rest of the dark card.
        let shown = self.anger(mono).1;
        let (image, opacity) = if self.snapshot.unpaid {
            (Image::CoinGrey, 0.55 * shown)
        } else {
            (Image::Coin, shown)
        };
        list.push(
            Id::Coin,
            Kind::Image {
                image,
                rect: coin,
                opacity,
            },
        );
        if !panel {
            return;
        }
        let d = coin.w;
        if t < 0.5 {
            // `#shine::before`: a band half the coin wide, tilted 35°, white 0.9 along its middle and clear
            // at its edges, pushed along its normal from −40px to 90px (of the 46px coin). The scene has no
            // gradients or rotation: 2-DIP rows, each three nested fills that add up to the gradient.
            let (sin, cos) = 35f32.to_radians().sin_cos();
            let travel = mix(-40.0, 90.0, run("power2.inOut", 0.0, 0.5)) / 46.0 * d;
            list.push(
                Id::CoinShine,
                Kind::PushClip {
                    rect: coin,
                    radius: d / 2.0,
                },
            );
            let mut y = 0.0;
            while y < d {
                let middle = coin.x - 0.35 * d + (travel - (y + 1.0 - 0.5 * d) * sin) / cos;
                for (part, alpha) in [(1.0, 0.15), (2.0 / 3.0, 0.353), (1.0 / 3.0, 0.545)] {
                    let half = 0.25 * d / cos * part;
                    list.fill(
                        Id::CoinShine,
                        Rect::new(middle - half, coin.y + y, half * 2.0, 2.0),
                        0.0,
                        Color { a: alpha, ..WHITE },
                    );
                }
                y += 2.0;
            }
            list.push(Id::CoinShine, Kind::PopClip);
        }
        if let Some((grow, alpha)) = self.coin_ring(mono) {
            list.push(
                Id::CoinRing,
                Kind::Border {
                    rect: scaled(coin, grow),
                    radius: d * grow / 2.0,
                    color: Color::hex(0xECC66E, alpha),
                    width: 2.0 * scale,
                },
            );
        }
        if t < FLASH {
            // `#ring`: a 2px border from the coin's size and 0.8 to 1.6 times and clear.
            let e = run("power2.out", 0.0, FLASH);
            let grow = mix(1.0, 1.6, e);
            list.push(
                Id::CoinRing,
                Kind::Border {
                    rect: scaled(coin, grow),
                    radius: d * grow / 2.0,
                    color: Color::hex(0xECC66E, mix(0.8, 0.0, e)),
                    width: 2.0 * grow * scale,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Odometer;
    use crate::salary::{Date, DateTime, Settings, hm};
    use crate::scene::{Font, TextMeasure};
    use crate::widget::{Now, Widget};

    #[test]
    fn digits_roll_forward_jump_when_fast_and_follow_the_length() {
        let mut odometer = Odometer::new(2);
        assert!(!odometer.set(9.95, true, 0.3, 0.0));
        assert_eq!(odometer.positions(0.0), (vec![9.0], vec![9.0, 5.0]));
        // 9.95 → 10.95 brings a new leading digit: every strip is rebuilt, nothing rolls through 19.
        assert!(!odometer.set(10.95, true, 0.3, 1.0));
        assert_eq!(odometer.positions(1.0), (vec![1.0, 0.0], vec![9.0, 5.0]));
        // 10.95 → 11.04 at 0.3 a second: the hundredths jump, the tenths roll 9 → 0 and the ones 0 → 1.
        assert!(odometer.set(11.04, true, 0.3, 1.0));
        let (integer, decimals) = odometer.positions(1.15);
        assert!(integer[0] == 1.0 && (integer[1] - 0.875).abs() < 1e-9);
        assert_eq!(decimals, vec![9.875, 4.0]);
        assert_eq!(odometer.positions(1.3), (vec![1.0, 1.0], vec![10.0, 4.0]));
        // Not rolling, and nonsense, never roll and never panic.
        assert!(!odometer.set(f64::NAN, false, 0.3, 2.0));
        assert_eq!(odometer.positions(2.0), (vec![0.0], vec![0.0, 0.0]));
        assert!(!odometer.set(f64::INFINITY, false, 0.3, 2.0));
    }

    struct Half;
    impl TextMeasure for Half {
        fn width(&self, text: &str, _: Font, size: f32, _: u16) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    #[test]
    fn frames_stop_once_the_last_tween_and_rolls_have_ended() {
        // Tuesday 11:59:59, one second before lunch stops the money: nothing else keeps the frames coming.
        let at = |mono: f64| Now {
            wall: DateTime {
                date: Date::new(2026, 11, 10),
                secs: 43199.0 + mono,
            },
            mono,
        };
        let settings = Settings {
            monthly_salary: 207360.0,
            pay_days_per_month: 24.0,
            work_start: hm(9, 0),
            work_end: hm(18, 0),
            lunch_start: hm(12, 0),
            lunch_end: hm(13, 0),
            lunch_enabled: true,
            is_expanded: true,
            ..Settings::default()
        };
        let mut w = Widget::new(settings, Box::new(Half), at(0.0));
        // The 0.9 s tween from 12:00:00 lands on 3240.0000: its last frame starts the 0.6 s flash.
        for frame in 10..=26 {
            let now = at(f64::from(frame) / 10.0);
            w.tick(now);
            if frame != 25 {
                assert_eq!(w.animating(now), frame < 25, "frame {frame}");
            }
        }
    }
}
