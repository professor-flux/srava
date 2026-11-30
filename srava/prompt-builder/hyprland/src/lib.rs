//! Hyprland: the chord, the capture, and the sounds the three moments
//! make.
//!
//! Linux only (`prompt-builder/docs/design.md` §2, Hyprland); elsewhere the
//! crate is empty.
#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

pub mod capture;
pub mod chord;
pub mod grants;
/// `pub`, so a window's owner outside this crate can place, pin and focus
/// it through `hyprctl` with the same deadline every call here has.
pub mod ipc;
pub mod model;
pub mod sound;
