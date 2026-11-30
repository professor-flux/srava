//! The port a settings page is drawn through, and what crosses it.

use std::fmt;
use std::sync::Arc;

use crate::{Emit, Field, Microphone, Modifier, Refusal, Settings, Value};

/// What a person did on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A change to apply at once, asking first when it would end sessions.
    Set(Value),
    /// A change the person has been asked about and agreed to.
    Confirm(Value),
    /// The page was opened.
    Open,
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub settings: Settings,
    /// The fields the environment set; drawn locked.
    pub from_env: Vec<Field>,
    pub choices: Choices,
    /// What became of the edit that caused this page, if one did.
    pub outcome: Option<Outcome>,
}

/// What a person can pick from on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    pub modifiers: Vec<Modifier>,
    /// The fewest and the most modifiers a chord holds.
    pub chord_size: (usize, usize),
    /// The microphones present when the page was opened; the system default is a choice of its own, not among them.
    pub microphones: Vec<Microphone>,
}

/// What became of one edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Saved(Field),
    Refused(Field, Refusal),
    /// The change would end this many open sessions; nothing is saved until
    /// the person confirms.
    Ask(Value, usize),
    /// Saved, but this run could not apply it.
    NotApplied(Field, String),
}

/// Where a person changes their settings.
pub trait SettingsScreen: Send + Sync {
    /// Starts the page; `emit` receives each edit.
    fn start(&self, emit: Emit<Edit>);
    /// Draws the page.
    fn show(&self, page: Page);
}

/// What only the running app knows, handed in when Settings is built.
#[derive(Clone)]
pub struct World {
    /// How many open sessions a change of agent would end.
    pub ends: Arc<dyn Fn() -> usize + Send + Sync>,
    /// The microphones present now.
    pub microphones: Arc<dyn Fn() -> Vec<Microphone> + Send + Sync>,
}

impl fmt::Debug for World {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("World { .. }")
    }
}
