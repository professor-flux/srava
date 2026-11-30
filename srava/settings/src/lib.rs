//! Settings (`settings/docs/design.md`): the values a person chooses, each
//! built only by checking it.

use std::sync::Arc;

pub mod chord;
mod effective;
mod file;
mod model;
mod screen;
mod store;

/// An absolute path on any host, for tests: `/work` is relative on Windows.
#[cfg(test)]
fn absolute(rest: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(rest)
}

pub use chord::{Chord, Chords, Modifier, Platform};
pub use effective::{Effective, Overrides, effective};
pub use file::{Loaded, Value, check, load, save};
pub use model::{Agent, CommandLine, Field, Folder, Microphone, Settings};
pub use screen::{Choices, Edit, Outcome, Page, SettingsScreen, World};
pub use store::Store;

/// Why a value was not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("`{0}` is not a modifier")]
    UnknownModifier(String),
    #[error("a chord needs at least one modifier")]
    NoModifier,
    #[error("this computer cannot watch that chord")]
    NotOnThisPlatform,
    #[error("the two chords must differ")]
    SameChords,
    #[error("the agent command is empty")]
    EmptyCommand,
    #[error("the folder must be an absolute path")]
    RelativeFolder,
    /// A key of the file holds a value of another TOML type; `.0` is what it
    /// should be.
    #[error("the value is not {0}")]
    WrongType(String),
    #[error("the setting could not be saved: {0}")]
    CannotSave(String),
}

/// A function that hands a value to whoever listens.
pub type Emit<T> = Arc<dyn Fn(T) + Send + Sync>;

/// Whether srava starts when a person logs in, through the operating system.
pub trait LoginItem: Send + Sync {
    /// Makes srava start (or not) at login.
    ///
    /// # Errors
    /// Why the operating system would not.
    fn set(&self, on: bool) -> Result<(), String>;

    /// Whether srava is set to start at login now.
    ///
    /// # Errors
    /// Why the operating system could not say.
    fn enabled(&self) -> Result<bool, String>;
}
