//! Session Manager, reduced to which session is current.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use agent_client_protocol_schema::v1::SessionId;
use srava_session_manager::{ChosenSession, Emit, Unopened};

use crate::Line;

/// Reports the current session a test chooses, the way `watch` does: at
/// once, then each change.
#[derive(Debug, Default)]
pub struct Chosen {
    line: Line<Option<SessionId>>,
    unopened: Line<Unopened>,
    current: Mutex<Option<SessionId>>,
    ensured: AtomicUsize,
    /// The session the next `ensure` opens, before it returns.
    opens: Mutex<Option<String>>,
}

impl Chosen {
    pub fn new() -> Self {
        Self::default()
    }

    /// The current session became `session`.
    pub fn choose(&self, session: Option<&str>) {
        let session = session.map(SessionId::new);
        (*self.current.lock().unwrap_or_else(PoisonError::into_inner)).clone_from(&session);
        self.line.report(session);
    }

    /// The next `ensure` opens `session` and reports it current before it
    /// returns, as a Session Manager whose agent answers at once would.
    pub fn opens_on_ensure(&self, session: &str) {
        *self.opens.lock().unwrap_or_else(PoisonError::into_inner) = Some(session.to_owned());
    }

    /// The agent could not open a session: `why`, reported to `unopened`.
    pub fn cannot_open(&self, why: Unopened) {
        self.unopened.report(why);
    }

    /// How many times a session was wanted current.
    pub fn ensured(&self) -> usize {
        self.ensured.load(Ordering::SeqCst)
    }
}

impl ChosenSession for Chosen {
    fn watch(&self, listener: Emit<Option<SessionId>>) {
        self.line.connect(listener);
        let current = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.line.report(current);
    }

    fn ensure(&self) {
        self.ensured.fetch_add(1, Ordering::SeqCst);
        let opens = self
            .opens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(session) = opens {
            self.choose(Some(&session));
        }
    }

    fn unopened(&self, listener: Emit<Unopened>) {
        self.unopened.connect(listener);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::Recorder;

    #[test]
    fn watch_hears_the_current_session_at_once_then_each_change() {
        let chosen = Chosen::new();
        chosen.choose(Some("s1"));
        let heard = Recorder::<Option<SessionId>>::new();
        let recording = heard.clone();

        chosen.watch(Arc::new(move |session| recording.record(session)));
        chosen.choose(None);

        assert_eq!(heard.seen(), vec![Some(SessionId::new("s1")), None]);
    }
}
