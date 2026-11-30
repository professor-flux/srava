//! Sounds a person can turn off while srava runs
//! (`launcher/docs/design.md` §3, Connecting).

use core::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use srava_prompt_builder::{Moment, Sounds};

/// The platform's sounds, played only while they are on.
pub struct Mute {
    inner: Arc<dyn Sounds>,
    on: AtomicBool,
}

impl fmt::Debug for Mute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mute")
            .field("on", &self.is_on())
            .finish_non_exhaustive()
    }
}

impl Mute {
    #[must_use]
    pub fn new(inner: Arc<dyn Sounds>, on: bool) -> Arc<Self> {
        Arc::new(Self {
            inner,
            on: AtomicBool::new(on),
        })
    }

    /// Sounds play from now on (`true`) or none does.
    pub fn set(&self, on: bool) {
        self.on.store(on, Ordering::SeqCst);
    }

    /// Whether sounds play now: what a sound this does not wrap asks before
    /// it plays.
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }
}

impl Sounds for Mute {
    fn play(&self, moment: Moment) {
        if self.is_on() {
            self.inner.play(moment);
        }
    }
}
