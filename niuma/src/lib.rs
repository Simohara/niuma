//! 牛马鼓励器: the testable half of the widget. Frozen public interface (ticket 01).
//!
//! Changing anything `pub` here goes through the coordinator first. Adding is cheap, renaming is not.
//!
//! | Spec module | Here | Implemented by |
//! |---|---|---|
//! | Core | [`salary`] | ticket 06 |
//! | Motion | [`motion`] | ticket 07 |
//! | 组件模型 (draw list) | [`scene`] | types only, done |
//! | 组件模型 (behaviour) | [`widget`] | tickets 10, 12–17 |
//! | Platform | [`platform`] | ticket 08 |
//!
//! Renderer and Shell are Win32-only and untested, so they live in the binary (`main.rs`), not here.
//!
//! Where this differs from the spec text, this file wins:
//! - The draw list has no transform item. Every coordinate is final, so tests read positions directly;
//!   a scale effect is a bigger rect. It gains icon and border items, which the spec forgot.
//!   The one exception is an icon's rotation about its own centre (ticket 23).
//! - There is no "move window" operation. The system moves the window while dragging and the Shell
//!   reports the result with [`widget::Widget::moved`].
//! - Text width feeds layout (right-aligned text, the chip, the countdown after the chip), so the
//!   widget takes a [`scene::TextMeasure`]. The Renderer implements it with DirectWrite, tests fake it.

// shortcut: bodies are todo!() until tickets 06–17 land, so parameters are unused; delete this line in ticket 19.
#![allow(unused_variables)]

pub use kit::motion;
pub mod platform;
pub mod salary;
pub mod scene;
pub mod strings;
#[expect(clippy::large_enum_variant, reason = "WindowOp carries the expanded Settings inline")]
pub mod widget;
