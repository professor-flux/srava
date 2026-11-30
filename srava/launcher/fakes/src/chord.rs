//! Prompt Builder's `Chord`, reduced to counting how it was started and stopped.

use std::sync::atomic::{AtomicUsize, Ordering};

use srava_prompt_builder::{Chord as ChordPort, Emit, Press};

use crate::Line;

/// Keeps its one listener, counts `start` and `stop`, and reports the
/// presses a test says a person made.
#[derive(Debug, Default)]
pub struct Chord {
    line: Line<Press>,
    starts: AtomicUsize,
    stops: AtomicUsize,
}

impl Chord {
    pub fn new() -> Self {
        Self::default()
    }

    /// The chord was pressed as `press`.
    pub fn press(&self, press: Press) {
        self.line.report(press);
    }

    /// How many times the chord was started.
    pub fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }

    /// How many times the chord was stopped.
    pub fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }
}

impl ChordPort for Chord {
    fn start(&self, emit: Emit<Press>) {
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.line.connect(emit);
    }
    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }
}
