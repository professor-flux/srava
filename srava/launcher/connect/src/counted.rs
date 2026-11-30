//! The sessions screen, with a count of the sessions it last showed
//! (`launcher/docs/design.md` §3, Connecting): what changing the agent
//! would end.

use core::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use srava_session_manager::{Action, Emit, Panel, SessionsScreen};

/// Forwards to Surface's sessions screen and remembers how many sessions
/// were open in the last panel it showed.
pub struct Counted {
    inner: Arc<dyn SessionsScreen>,
    open: AtomicUsize,
}

impl fmt::Debug for Counted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Counted")
            .field("open", &self.open())
            .finish_non_exhaustive()
    }
}

impl Counted {
    #[must_use]
    pub fn new(inner: Arc<dyn SessionsScreen>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            open: AtomicUsize::new(0),
        })
    }

    /// The sessions open in the panel last shown.
    #[must_use]
    pub fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }
}

impl SessionsScreen for Counted {
    fn start(&self, emit: Emit<Action>) {
        self.inner.start(emit);
    }

    fn show(&self, panel: Panel) {
        self.open.store(panel.open.len(), Ordering::SeqCst);
        self.inner.show(panel);
    }
}
