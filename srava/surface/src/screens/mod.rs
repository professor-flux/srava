//! Surface's rules for how a component's data is drawn: pure, with no
//! window, so each is a test on any host.
//!
//! One folder per window — `answer`, `consent`, `listening`, `overlay`,
//! `sessions`, `settings` — holding what that window shows after a sequence of values
//! and when it may be answered. `names` is shared: the answer card learns
//! what a person calls each session, and the consent card names the
//! session that asks by it. `keyboard` is the one rule three windows share:
//! which of them holds the keyboard.
//!
//! A component's port (`TurnScreen`, `QuestionScreen`, …) says only what
//! data is handed over; how it is drawn is decided here. Rendering is
//! behind a trait per window (`answer::Present`,
//! `consent::questions::Present`, `consent::grants::Grants`), which the
//! windows implement.

#![forbid(unsafe_code)]

pub mod answer;
pub mod consent;
pub(crate) mod keyboard;
pub mod listening;
pub mod names;
pub(crate) mod overlay;
pub(crate) mod sessions;
pub(crate) mod settings;
