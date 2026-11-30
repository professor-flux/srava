//! How Launcher connects the components (`launcher/docs/design.md` §3,
//! Connecting): which session each prompt is handed to, the one listener
//! Agent Link takes, and `wire`, which builds Session Manager and Turn View
//! and connects every part. `Live`, `Rechord`, `Repointer`, `Mute` and
//! `Counted`, which let a setting change while srava runs.

#![forbid(unsafe_code)]

pub mod addresser;
pub mod addressing;
mod counted;
mod listen;
mod live;
mod mute;
mod rechord;
mod wire;

pub use addresser::Addresser;
pub use counted::Counted;
pub use listen::listen;
pub use live::{Live, Template};
pub use mute::Mute;
pub use rechord::{Rechord, Repointer};
pub use wire::{Parts, Wired, wire};
