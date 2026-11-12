//! Application setup and the adapter to the shared widget runtime.
#![windows_subsystem = "windows"]

#[cfg(test)]
use kit::{platform, scene};
#[cfg(test)]
macro_rules! renderer_tests {
    () => {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/renderer_tests.rs"));
    };
}
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../widget-kit/kit/src/renderer.rs"]
mod renderer_test_subject;
#[cfg(not(test))]
use kit::shell as runtime;
#[cfg(test)]
use renderer_test_subject as renderer;

#[cfg(test)]
macro_rules! shell_tests {
    () => {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/shell_tests.rs"));
    };
}
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../widget-kit/kit/src/shell.rs"]
mod runtime;

mod adapter;

fn main() -> windows::core::Result<()> {
    adapter::run()
}
