//! The chord, replaceable while Prompt Builder holds it
//! (`launcher/docs/design.md` §3, Connecting): Prompt Builder starts its
//! chord once, and a person changes which keys it watches after that.

use core::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use srava_prompt_builder::{Chord, DisplayPoints, Emit, Point, Pointer, Press};

/// A chord that can be swapped for another one, with Prompt Builder none
/// the wiser: what it started is what the current chord reports to.
///
/// The chord swapped out is stopped, and anything it reports afterwards
/// reaches nobody, so a press that was on its way when the keys changed
/// cannot be taken for the new keys'.
pub struct Rechord {
    inner: Mutex<Inner>,
    /// Which chord may be heard: a chord's reports carry the number it was
    /// started under, and only the current number passes.
    generation: Arc<AtomicU64>,
}

struct Inner {
    current: Arc<dyn Chord>,
    /// What Prompt Builder started this with; `None` until it does.
    emit: Option<Emit<Press>>,
}

impl fmt::Debug for Rechord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rechord").finish_non_exhaustive()
    }
}

impl Rechord {
    #[must_use]
    pub fn new(first: Arc<dyn Chord>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                current: first,
                emit: None,
            }),
            generation: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Stops the chord being watched and watches `next`, which reports to
    /// whoever this was started with. A chord replaced before this was
    /// started is stopped all the same, and `next` starts when this does.
    pub fn replace(&self, next: Arc<dyn Chord>) {
        // The number is taken with the chord, under one lock, so two replaces
        // cannot leave the current chord holding the older number.
        let (previous, started, mine) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let previous = std::mem::replace(&mut inner.current, next);
            let started = inner
                .emit
                .clone()
                .map(|emit| (Arc::clone(&inner.current), emit));
            (
                previous,
                started,
                self.generation.fetch_add(1, Ordering::SeqCst) + 1,
            )
        };
        previous.stop();
        if let Some((next, emit)) = started {
            // Another replace made while `previous` stopped has already
            // stopped `next`; starting it now would leave it watching.
            if self.generation.load(Ordering::SeqCst) == mine {
                next.start(self.only_while_current(mine, emit));
            }
        }
    }

    /// `emit`, silent once another chord is the current one.
    fn only_while_current(&self, mine: u64, emit: Emit<Press>) -> Emit<Press> {
        let generation = Arc::clone(&self.generation);
        Arc::new(move |press| {
            if generation.load(Ordering::SeqCst) == mine {
                emit(press);
            }
        })
    }
}

impl Chord for Rechord {
    fn start(&self, emit: Emit<Press>) {
        let (current, mine) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.emit = Some(Arc::clone(&emit));
            (
                Arc::clone(&inner.current),
                self.generation.load(Ordering::SeqCst),
            )
        };
        current.start(self.only_while_current(mine, emit));
    }

    fn stop(&self) {
        let current = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.emit = None;
            Arc::clone(&inner.current)
        };
        current.stop();
    }
}

/// The pointer that goes with a chord which is also one (macOS's helper
/// watches the pointer while a chord is held): swapped along with it, so a
/// drawing under the new keys is followed by the new helper.
pub struct Repointer {
    inner: Mutex<PointerInner>,
}

struct PointerInner {
    current: Arc<dyn Pointer>,
    /// Who is watching now; `None` when nobody is.
    emit: Option<Emit<Point<DisplayPoints>>>,
}

impl fmt::Debug for Repointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Repointer").finish_non_exhaustive()
    }
}

impl Repointer {
    #[must_use]
    pub fn new(first: Arc<dyn Pointer>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(PointerInner {
                current: first,
                emit: None,
            }),
        })
    }

    /// Stops the pointer being watched and, if a drawing is following it,
    /// has `next` follow it instead.
    pub fn replace(&self, next: Arc<dyn Pointer>) {
        let (previous, watching) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let previous = std::mem::replace(&mut inner.current, next);
            let watching = inner
                .emit
                .clone()
                .map(|emit| (Arc::clone(&inner.current), emit));
            (previous, watching)
        };
        previous.stop();
        if let Some((next, emit)) = watching {
            next.watch(emit);
        }
    }
}

impl Pointer for Repointer {
    fn watch(&self, emit: Emit<Point<DisplayPoints>>) {
        let current = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.emit = Some(Arc::clone(&emit));
            Arc::clone(&inner.current)
        };
        current.watch(emit);
    }

    fn stop(&self) {
        let current = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.emit = None;
            Arc::clone(&inner.current)
        };
        current.stop();
    }
}
