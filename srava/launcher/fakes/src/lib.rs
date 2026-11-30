//! Substitutes for the ports Launcher connects: Agent Link's `AgentLink`,
//! Prompt Builder's `Prompts`, Turn View's `Turns`, Session Manager's
//! `ChosenSession`, and the screens `wire` is given — so what Launcher hands
//! on is reachable with no screen or agent present.
//! Prompt Builder's world and screen substitutes are its own, in its tests.
//!
//! What substitutes cannot reach is checked by hand
//! (`launcher/docs/design.md` §1, Test substitutes), rather than becoming a test that cannot
//! check what it is named for.
//!
//! Every substitute here releases its lock before calling an `Emit`, which is
//! the obligation stated on that type: a report that re-enters the substitute
//! deadlocks against the call that caused it. [`Line`] is where that is
//! honoured, once, rather than in each of them.
//!
//! | operation | substitute |
//! |---|---|
//! | Agent Link's `AgentLink` | [`link::Link`] |
//! | Prompt Builder's `Prompts` | [`prompts::Prompts`] |
//! | run a turn (Turn View's `Turns`) | [`turns::Turns`] |
//! | know the current session (Session Manager's `ChosenSession`) | [`chosen::Chosen`] |
//! | Prompt Builder's `Chord` | [`chord::Chord`] |
//! | the screens `wire` is given, Settings' page, Prompt Builder's sounds | [`Recorder`] |

#![forbid(unsafe_code)]

pub mod chord;
pub mod chosen;
pub mod link;
pub mod prompts;
mod screens;
pub mod turns;

use core::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use srava_session_manager::Emit;

/// The way back, kept until a test uses it.
///
/// A port hands an adapter an [`Emit`] and expects to hear from it later,
/// from outside the call that was handed it. Each substitute keeps its one
/// here, and [`Line::report`] clones the handle out and drops the lock before
/// calling it.
///
/// Reporting with nobody connected does nothing, exactly as an adapter that
/// has not been started has nobody to tell.
pub struct Line<T> {
    emit: Mutex<Option<Emit<T>>>,
}

impl<T> Default for Line<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> fmt::Debug for Line<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Line")
            .field("connected", &self.is_connected())
            .finish()
    }
}

impl<T> Line<T> {
    pub fn new() -> Self {
        Self {
            emit: Mutex::new(None),
        }
    }

    /// What a port's `start` does. A second `start` replaces the first.
    pub fn connect(&self, emit: Emit<T>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }

    pub fn is_connected(&self) -> bool {
        self.emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Report an input. The lock is released before the call, so a receiver
    /// that reaches back into this substitute does not deadlock against it.
    pub fn report(&self, item: T) {
        let emit = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(emit) = emit {
            emit(item);
        }
    }
}

/// Records what a surface was shown, so a test can assert that nothing was
/// dropped on the way.
///
/// `Default` and `Clone` are written out rather than derived: deriving them
/// would demand `T: Default` and `T: Clone`, and this holds a shared handle
/// whose cloning has nothing to do with what it records.
#[derive(Debug)]
pub struct Recorder<T> {
    seen: Arc<Mutex<Vec<T>>>,
}

impl<T> Default for Recorder<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for Recorder<T> {
    fn clone(&self) -> Self {
        Self {
            seen: Arc::clone(&self.seen),
        }
    }
}

impl<T> Recorder<T> {
    pub fn new() -> Self {
        Self {
            seen: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn record(&self, item: T) {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(item);
    }

    pub fn len(&self) -> usize {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T: Clone> Recorder<T> {
    /// Everything recorded so far. Leaves the record in place.
    pub fn seen(&self) -> Vec<T> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deriving `Default` on `Recorder` would have imposed `T: Default`, and
    /// the types it exists to record do not have one.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct NoDefault(u8);

    #[test]
    fn a_recorder_needs_nothing_of_what_it_records() {
        let recorder = Recorder::<NoDefault>::default();
        assert!(recorder.is_empty());
        recorder.record(NoDefault(7));
        assert_eq!(recorder.seen(), vec![NoDefault(7)]);
    }

    #[test]
    fn a_clone_records_into_the_same_place() {
        let recorder = Recorder::<u8>::new();
        let handle = recorder.clone();
        handle.record(1);
        recorder.record(2);
        assert_eq!(recorder.seen(), vec![1, 2]);
        assert_eq!(handle.len(), 2);
    }

    #[test]
    fn a_line_with_nobody_connected_reports_to_nobody() {
        let line = Line::<u8>::new();
        assert!(!line.is_connected());
        line.report(1);
    }

    #[test]
    fn a_line_reports_to_whoever_connected_last() {
        let line = Line::<u8>::new();
        let first = Recorder::<u8>::new();
        let second = Recorder::<u8>::new();

        let handle = first.clone();
        line.connect(Arc::new(move |n| handle.record(n)));
        line.report(1);

        let handle = second.clone();
        line.connect(Arc::new(move |n| handle.record(n)));
        line.report(2);

        assert_eq!(first.seen(), vec![1]);
        assert_eq!(second.seen(), vec![2]);
    }

    #[test]
    fn a_receiver_may_reach_back_into_the_line_it_was_called_from() {
        // The obligation `Emit` states, checked: reporting releases the lock
        // first, so this does not deadlock against itself.
        let line = Arc::new(Line::<u8>::new());
        let seen = Recorder::<u8>::new();

        let inner = Arc::clone(&line);
        let handle = seen.clone();
        line.connect(Arc::new(move |n| {
            handle.record(n);
            if n == 1 {
                assert!(inner.is_connected());
            }
        }));

        line.report(1);
        assert_eq!(seen.seen(), vec![1]);
    }
}
