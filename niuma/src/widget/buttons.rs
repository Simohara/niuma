//! Button motion: variant B of `spike/proto-buttons/index.html` (`VARIANTS.B`), for the pin, the gear,
//! the close button and the view toggle.
//!
//! A button's look is twelve numbers. Pointer feedback tweens them straight to the current look
//! (`settle`); a state change plays per-part tracks of keyframes and then settles (`change`). Colours
//! and opacity never ride a back or elastic ease: every timing carries a second ease for them.

use super::ease;
use crate::motion::{Ease, Spec, Tween};
use std::ops::Range;

pub(super) type Look = [f32; 12];

// The buttons, as indices into `Widget::motion`.
pub(super) const PIN: usize = 0;
pub(super) const GEAR: usize = 1;
pub(super) const CLOSE: usize = 2;
pub(super) const TOGGLE: usize = 3;

// The look of a title-bar icon button. Plate colours are shares mixed over the window colour, so they
// stay solid (the gear's knobs are filled with the plate colour) and follow the window colour of each view.
/// Plate: share of black.
pub(super) const DARK: usize = 0;
/// Plate: share of green.
pub(super) const TINT: usize = 1;
/// Plate scale about its centre.
pub(super) const PLATE: usize = 2;
/// Icon colour, 0 ink to 1 green.
pub(super) const FG: usize = 3;
pub(super) const ALPHA: usize = 4;
pub(super) const SCALE: usize = 5;
/// Icon rotation in degrees, clockwise.
pub(super) const TURN: usize = 6;
pub(super) const X: usize = 7;
pub(super) const Y: usize = 8;
/// The first of the gear's three knob offsets along their lines, in units of the icon's 16-unit box.
pub(super) const KNOB: usize = 9;
const ICON_PAINT: [bool; 12] = [
    true, true, false, true, true, false, false, false, false, false, false, false,
];

// The look of the view toggle: its plate, then the "展开" layer and the "迷你悬窗" layer.
/// Plate: share of white.
pub(super) const T_WHITE: usize = 0;
/// Plate: share of black.
pub(super) const T_DARK: usize = 1;
/// Border: share of black.
pub(super) const T_BORDER: usize = 2;
pub(super) const T_PLATE: usize = 3;
/// A label layer is opacity, y offset, scale: the mini view's "展开" from here, the panel's from `P_LAYER`.
pub(super) const M_LAYER: usize = 4;
pub(super) const P_LAYER: usize = 7;
/// Rotation of each layer's icon.
pub(super) const M_TURN: usize = 10;
pub(super) const P_TURN: usize = 11;
const TOGGLE_PAINT: [bool; 12] = [
    true, true, true, false, true, false, false, true, false, false, false, false,
];

/// A tween's length, its ease, and the ease of colours and opacity.
pub(super) struct Timing {
    d: f64,
    e: &'static str,
    ce: &'static str,
}

// `VARIANTS.B.t`.
pub(super) const ENTER: Timing = Timing {
    d: 0.15,
    e: "back.out(2)",
    ce: "power2.out",
};
pub(super) const LEAVE: Timing = Timing {
    d: 0.15,
    e: "power2.out",
    ce: "power2.out",
};
pub(super) const DOWN: Timing = Timing {
    d: 0.1,
    e: "power3.out",
    ce: "power3.out",
};
pub(super) const UP: Timing = Timing {
    d: 0.45,
    e: "elastic.out(1, 0.45)",
    ce: "power2.out",
};

/// One keyframe of a part's track: `to` lists the channels it moves. An empty one waits.
struct Key {
    timing: Timing,
    to: &'static [(usize, f32)],
}

const fn key(d: f64, e: &'static str, ce: &'static str, to: &'static [(usize, f32)]) -> Key {
    Key {
        timing: Timing { d, e, ce },
        to,
    }
}
const fn wait(d: f64) -> Key {
    key(d, "none", "none", &[])
}

/// A state change: each part (a range of channels) plays its keys one after another, then every channel
/// settles on the new look. `swap_at`: when the pin's outline and filled icons trade places.
pub(super) struct Change {
    tracks: &'static [(Range<usize>, &'static [Key])],
    swap_at: f64,
    settle: Timing,
}

const ICON: Range<usize> = FG..KNOB;

pub(super) const PIN_ON: Change = Change {
    tracks: &[
        (
            ICON,
            &[
                // Lift, then stab.
                key(
                    0.12,
                    "power2.out",
                    "power2.out",
                    &[(X, 2.5), (Y, -2.5), (TURN, 12.0), (SCALE, 0.95)],
                ),
                key(
                    0.08,
                    "power3.in",
                    "power3.in",
                    &[(X, -1.0), (Y, 1.0), (TURN, 0.0), (SCALE, 0.9)],
                ),
            ],
        ),
        // The plate flashes at the impact.
        (
            DARK..FG,
            &[
                wait(0.2),
                key(0.0, "none", "none", &[(DARK, 0.0), (TINT, 0.16), (PLATE, 0.88)]),
            ],
        ),
    ],
    swap_at: 0.2,
    settle: Timing {
        d: 0.32,
        e: "back.out(3)",
        ce: "power2.out",
    },
};
pub(super) const PIN_OFF: Change = Change {
    // Grip, then yank.
    tracks: &[(
        ICON,
        &[key(
            0.07,
            "power2.in",
            "power2.in",
            &[(X, -0.6), (Y, 0.6), (SCALE, 0.88)],
        )],
    )],
    swap_at: 0.07,
    settle: Timing {
        d: 0.4,
        e: "back.out(3.5)",
        ce: "power2.out",
    },
};
const SLIDE: Timing = Timing {
    d: 0.42,
    e: "back.out(2.2)",
    ce: "power2.out",
};
/// The knobs leave one after another, 0.05 s apart.
pub(super) const GEAR_ON: Change = Change {
    tracks: &[(KNOB + 1..KNOB + 2, &[wait(0.05)]), (KNOB + 2..KNOB + 3, &[wait(0.1)])],
    swap_at: 0.0,
    settle: SLIDE,
};
pub(super) const GEAR_OFF: Change = Change {
    tracks: &[(KNOB + 1..KNOB + 2, &[wait(0.05)]), (KNOB..KNOB + 1, &[wait(0.1)])],
    swap_at: 0.0,
    settle: SLIDE,
};
const TOGGLE_SETTLE: Timing = Timing {
    d: 0.45,
    e: "elastic.out(1, 0.5)",
    ce: "power2.out",
};
// The labels roll the way the window's top edge moves: up when it grows, down when it shrinks.
pub(super) const TO_PANEL: Change = Change {
    tracks: &[
        (
            M_LAYER..P_LAYER,
            &[key(
                0.16,
                "power2.in",
                "power2.in",
                &[(M_LAYER, 0.0), (M_LAYER + 1, -10.0), (M_LAYER + 2, 0.9)],
            )],
        ),
        (
            P_LAYER..M_TURN,
            &[
                key(
                    0.0,
                    "none",
                    "none",
                    &[(P_LAYER, 0.0), (P_LAYER + 1, 12.0), (P_LAYER + 2, 0.9)],
                ),
                wait(0.12),
                key(
                    0.34,
                    "back.out(1.8)",
                    "power1.out",
                    &[(P_LAYER, 1.0), (P_LAYER + 1, 0.0), (P_LAYER + 2, 1.0)],
                ),
            ],
        ),
        (
            P_TURN..P_TURN + 1,
            &[
                key(0.0, "none", "none", &[(P_TURN, -90.0)]),
                wait(0.12),
                key(0.4, "back.out(2)", "back.out(2)", &[(P_TURN, 0.0)]),
            ],
        ),
    ],
    swap_at: 0.0,
    settle: TOGGLE_SETTLE,
};
pub(super) const TO_MINI: Change = Change {
    tracks: &[
        (
            P_LAYER..M_TURN,
            &[key(
                0.16,
                "power2.in",
                "power2.in",
                &[(P_LAYER, 0.0), (P_LAYER + 1, 10.0), (P_LAYER + 2, 0.9)],
            )],
        ),
        (
            M_LAYER..P_LAYER,
            &[
                key(
                    0.0,
                    "none",
                    "none",
                    &[(M_LAYER, 0.0), (M_LAYER + 1, -12.0), (M_LAYER + 2, 0.9)],
                ),
                wait(0.12),
                key(
                    0.34,
                    "back.out(1.8)",
                    "power1.out",
                    &[(M_LAYER, 1.0), (M_LAYER + 1, 0.0), (M_LAYER + 2, 1.0)],
                ),
            ],
        ),
        (
            M_TURN..M_TURN + 1,
            &[
                key(0.0, "none", "none", &[(M_TURN, 90.0)]),
                wait(0.12),
                key(0.4, "back.out(2)", "back.out(2)", &[(M_TURN, 0.0)]),
            ],
        ),
    ],
    swap_at: 0.0,
    settle: TOGGLE_SETTLE,
};

/// `VARIANTS.B`'s `pin`, `gear` and `close` looks. `on`: pinned on top, or the settings page open.
pub(super) fn icon_look(button: usize, on: bool, hover: bool, down: bool) -> Look {
    let mut look = [0.0; 12];
    (look[PLATE], look[ALPHA], look[SCALE]) = (0.6, 1.0, 1.0);
    match (button, on) {
        // Pulled out and leaning until it is pinned.
        (PIN, false) => (look[ALPHA], look[TURN], look[X], look[Y]) = (0.5, 22.0, 1.5, -1.5),
        (PIN, true) => look[FG] = 1.0,
        (GEAR, true) => {
            (look[TINT], look[PLATE], look[FG]) = (0.12, 1.0, 1.0);
            look[KNOB..].copy_from_slice(&[6.0, -6.0, 3.0]);
        }
        _ => {}
    }
    // The open gear keeps a green plate; every other plate is neutral.
    let shade = if button == GEAR && on { TINT } else { DARK };
    if hover {
        (look[PLATE], look[shade]) = (1.0, if shade == TINT { 0.16 } else { 0.08 });
        if button == PIN && !on {
            look[ALPHA] = 0.85;
        }
    }
    if down {
        (look[PLATE], look[SCALE], look[shade]) = (0.92, 0.8, if shade == TINT { 0.22 } else { 0.13 });
    }
    look
}

/// `VARIANTS.B.toggle`. `panel`: the label shown is the panel's "迷你悬窗".
pub(super) fn toggle_look(panel: bool, hover: bool, down: bool) -> Look {
    let mut look = [0.0; 12];
    (look[T_WHITE], look[T_BORDER], look[T_PLATE]) = (0.25, 0.15, 1.0);
    (look[M_LAYER + 2], look[P_LAYER + 2]) = (1.0, 1.0);
    look[if panel { P_LAYER } else { M_LAYER }] = 1.0;
    if hover {
        (look[T_WHITE], look[T_BORDER]) = (0.7, 0.235);
    }
    if down {
        (look[T_WHITE], look[T_DARK], look[T_PLATE]) = (0.0, 0.036, 0.93);
    }
    look
}

/// Button-only scheduling: equal targets add no step; deferred feedback replaces itself.
struct Track {
    tween: Tween,
    start: f64,
    target: f32,
    own: Option<(Tween, f32)>,
}

impl Track {
    fn restart(&mut self, mono: f64) {
        self.target = self.tween.value(mono);
        self.tween.set(self.target, mono);
        self.start = mono;
        self.own = None;
    }
    fn step(&mut self, at: f64, d: f64, to: f32, ease: Ease) {
        if self.target != to {
            self.tween.then(
                to,
                Spec {
                    duration: d,
                    ease,
                    delay: (self.start + at - self.tween.end()).max(0.0),
                    repeat: 0,
                    yoyo: false,
                },
            );
            self.target = to;
        }
    }
}

/// One button's animation. Sampling it is a pure read; nothing in it advances with time.
pub(super) struct Motion {
    channels: [Track; 12],
    paint: &'static [bool; 12],
    pub hover: bool,
    pub down: bool,
    /// When the running state change ends. Pointer feedback waits for it; a press does not.
    changing: f64,
    swap: f64,
}

impl Motion {
    pub fn new(look: Look, toggle: bool) -> Motion {
        Motion {
            channels: look.map(|from| Track {
                tween: Tween::new(from),
                start: 0.0,
                target: from,
                own: None,
            }),
            paint: if toggle { &TOGGLE_PAINT } else { &ICON_PAINT },
            hover: false,
            down: false,
            changing: f64::NEG_INFINITY,
            swap: f64::NEG_INFINITY,
        }
    }

    pub fn values(&self, mono: f64) -> Look {
        std::array::from_fn(|i| self.channels[i].tween.value(mono))
    }

    /// True until every channel rests on its look.
    pub fn moving(&self, mono: f64) -> bool {
        self.channels.iter().any(|c| c.tween.moving(mono))
    }

    /// Whether the state change that began before `mono` is still playing.
    pub fn changing(&self, mono: f64) -> bool {
        mono < self.changing
    }

    /// The pin's icon: the new state's from the swap on.
    pub fn swapped(&self, mono: f64) -> bool {
        mono >= self.swap
    }

    fn eases(&self, timing: &Timing) -> [Ease; 12] {
        let (e, ce) = (ease(timing.e), ease(timing.ce));
        self.paint.map(|paint| if paint { ce } else { e })
    }

    /// Pointer feedback: tween straight to `look`, dropping whatever was playing.
    pub fn settle(&mut self, look: &Look, timing: &Timing, mono: f64) {
        let eases = self.eases(timing);
        for (i, channel) in self.channels.iter_mut().enumerate() {
            channel.restart(mono);
            channel.step(0.0, timing.d, look[i], eases[i]);
        }
        (self.changing, self.swap) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    }

    /// A state change: the tracks, then every channel settles on `look`.
    pub fn change(&mut self, look: &Look, change: &Change, mono: f64) {
        let mut settle_at = [0.0; 12];
        for channel in &mut self.channels {
            channel.restart(mono);
        }
        for (part, keys) in change.tracks {
            let mut at = 0.0;
            for key in *keys {
                let eases = self.eases(&key.timing);
                for &(i, to) in key.to {
                    self.channels[i].step(at, key.timing.d, to, eases[i]);
                }
                at += key.timing.d;
            }
            settle_at[part.clone()].fill(at);
        }
        let eases = self.eases(&change.settle);
        for (i, channel) in self.channels.iter_mut().enumerate() {
            channel.step(settle_at[i], change.settle.d, look[i], eases[i]);
            channel.own = Some((channel.tween.clone(), channel.target));
        }
        self.changing = self.channels.iter().map(|c| c.tween.end()).fold(mono, f64::max);
        self.swap = mono + change.swap_at;
    }

    /// The pointer came or went during a state change: the feedback plays once the change has ended.
    pub fn defer(&mut self, look: &Look, timing: &Timing) {
        let eases = self.eases(timing);
        for (i, channel) in self.channels.iter_mut().enumerate() {
            if let Some((tween, target)) = &channel.own {
                channel.tween = tween.clone();
                channel.target = *target;
            }
            channel.step(self.changing - channel.start, timing.d, look[i], eases[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_plays_its_tracks_then_rests_exactly_on_the_look() {
        let off = icon_look(PIN, false, false, false);
        let on = icon_look(PIN, true, true, false);
        let mut pin = Motion::new(off, false);
        assert!(!pin.moving(0.0));
        pin.change(&on, &PIN_ON, 0.0);
        // Lifted at 0.12 s, stabbed in by 0.2 s; the plate flashes green and the icons swap right then.
        let v = pin.values(0.12);
        assert_eq!((v[X], v[Y], v[TURN], v[SCALE]), (2.5, -2.5, 12.0, 0.95));
        assert!(!pin.swapped(0.19) && pin.values(0.19)[TINT] == 0.0);
        let v = pin.values(0.2);
        assert_eq!((v[X], v[TURN], v[TINT], v[PLATE]), (-1.0, 0.0, 0.16, 0.88));
        assert!(pin.swapped(0.2) && pin.changing(0.5) && pin.moving(0.5));
        // The colour follows power2.out, so it never leaves its two ends while the shape overshoots.
        for t in 0..32 {
            let v = pin.values(0.2 + f64::from(t) / 100.0);
            assert!((0.0..=0.16).contains(&v[TINT]) && (0.0..=0.08).contains(&v[DARK]));
        }
        assert_eq!(pin.values(0.52), on);
        assert!(!pin.moving(0.52) && !pin.changing(0.52));
    }

    #[test]
    fn feedback_during_a_change_waits_for_its_end_and_a_press_does_not() {
        let mut gear = Motion::new(icon_look(GEAR, false, true, false), false);
        gear.change(&icon_look(GEAR, true, true, false), &GEAR_ON, 0.0);
        // The pointer leaves mid-change: the change still ends on its own look, then the leave plays.
        let left = icon_look(GEAR, true, false, false);
        gear.defer(&left, &LEAVE);
        assert_eq!(gear.values(0.52), icon_look(GEAR, true, true, false));
        assert_eq!(gear.values(0.67), left);
        // It comes back before the end: nothing is left to play.
        gear.defer(&icon_look(GEAR, true, true, false), &ENTER);
        assert!(!gear.moving(0.52));
        // A press cuts in at once.
        let pressed = icon_look(GEAR, true, true, true);
        gear.settle(&pressed, &DOWN, 0.2);
        assert!(!gear.changing(0.2));
        assert_eq!(gear.values(0.3), pressed);
    }
}
