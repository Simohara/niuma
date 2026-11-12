//! The first run of a packed niuma.exe: restores the real program packed after this stub by
//! tools/pack.py, puts it in this file's place and starts it.
//!
//! Every packed file carries the stub, so it has neither the standard library nor the C runtime.
#![cfg_attr(not(test), no_std, no_main, windows_subsystem = "windows")]

#[cfg(not(test))]
mod stub;
mod unpack;
