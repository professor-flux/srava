//! Turn View, reduced to the prompts it was handed.

use core::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use srava_turn_view::{ContentBlock, SessionId, Turns as TurnsPort, Unopened};

use crate::Recorder;

/// What a test does as a prompt arrives.
type Hook = Arc<dyn Fn(usize) + Send + Sync>;

/// Records each prompt, with the session it was handed for.
#[derive(Default)]
pub struct Turns {
    prompts: Recorder<(SessionId, Vec<ContentBlock>)>,
    unsent: Recorder<(Vec<ContentBlock>, Unopened)>,
    arrived: AtomicUsize,
    on_prompt: Mutex<Option<Hook>>,
}

impl fmt::Debug for Turns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Turns")
            .field("prompts", &self.prompts.len())
            .finish_non_exhaustive()
    }
}

impl Turns {
    pub fn new() -> Self {
        Self::default()
    }

    /// The prompts handed on, as the blocks they carried.
    pub fn prompts(&self) -> Vec<Vec<ContentBlock>> {
        self.prompts
            .seen()
            .into_iter()
            .map(|(_, blocks)| blocks)
            .collect()
    }

    /// The session each prompt was handed for.
    pub fn sessions(&self) -> Vec<SessionId> {
        self.prompts
            .seen()
            .into_iter()
            .map(|(session, _)| session)
            .collect()
    }

    /// The prompts handed on unsent, each with why no session took it.
    pub fn unsent(&self) -> Vec<(Vec<ContentBlock>, Unopened)> {
        self.unsent.seen()
    }

    /// `hook(n)` runs as the n-th prompt (from 1) arrives, before it is
    /// recorded and with no lock held: what a real Turn View's listeners may
    /// do from inside `prompt`.
    pub fn on_prompt(&self, hook: impl Fn(usize) + Send + Sync + 'static) {
        *self
            .on_prompt
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(hook));
    }
}

impl TurnsPort for Turns {
    fn prompt(&self, session: SessionId, asked: Vec<ContentBlock>) {
        let n = self.arrived.fetch_add(1, Ordering::SeqCst) + 1;
        let hook = self
            .on_prompt
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(hook) = hook {
            hook(n);
        }
        self.prompts.record((session, asked));
    }

    fn unsent(&self, asked: Vec<ContentBlock>, why: Unopened) {
        self.unsent.record((asked, why));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_is_kept_with_its_session() {
        let turns = Turns::new();
        turns.prompt(SessionId::new("s1"), vec![ContentBlock::from("hi")]);

        assert_eq!(turns.sessions(), vec![SessionId::new("s1")]);
        assert_eq!(turns.prompts(), vec![vec![ContentBlock::from("hi")]]);
    }
}
