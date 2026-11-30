//! The components on the current agent, rebuilt when the agent changes
//! (`launcher/docs/design.md` §3, Connecting).

use core::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use srava_agent_link::AgentLink;
use srava_prompt_builder::Prompts;
use srava_session_manager::SessionsScreen;
use srava_turn_view::{QuestionScreen, TurnScreen};

use crate::{Parts, Wired, wire};

/// What `wire` is given that does not change with the agent: the screens,
/// Prompt Builder, and where a new session works to begin with.
pub struct Template {
    pub directory: PathBuf,
    pub sessions: Arc<dyn SessionsScreen>,
    pub cards: Arc<dyn TurnScreen>,
    pub questions: Arc<dyn QuestionScreen>,
    pub prompts: Arc<dyn Prompts>,
}

/// The type only: what the parts hold is a person's.
impl fmt::Debug for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Template").finish_non_exhaustive()
    }
}

/// Session Manager, Turn View and their connections on one agent's link,
/// and the next agent's when the person switches.
///
/// A switch builds the components anew on the new link and lets the old
/// ones go. Every connection is weak, so what the old link reports after
/// that reaches nothing; the screens are the same ones, which the new
/// components take over. Whoever ends the old agent does so before
/// replacing it, so its questions have been withdrawn by its `Left`.
pub struct Live {
    template: Template,
    inner: Mutex<Inner>,
}

struct Inner {
    /// Where a new session works: the last folder chosen.
    directory: PathBuf,
    wired: Option<Arc<Wired>>,
}

impl fmt::Debug for Live {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Live").finish_non_exhaustive()
    }
}

impl Live {
    /// Nothing is connected until the first `replace`.
    #[must_use]
    pub fn new(template: Template) -> Self {
        let directory = template.directory.clone();
        Self {
            template,
            inner: Mutex::new(Inner {
                directory,
                wired: None,
            }),
        }
    }

    /// Connects the components to `link`, in place of any on an agent
    /// before it. The lock is never held while a component is built or
    /// dropped: both reach the screens.
    pub fn replace(&self, link: Arc<dyn AgentLink>) {
        let directory = self.lock().directory.clone();
        let wired = Arc::new(wire(Parts {
            link,
            directory: directory.clone(),
            sessions: Arc::clone(&self.template.sessions),
            cards: Arc::clone(&self.template.cards),
            questions: Arc::clone(&self.template.questions),
            prompts: Arc::clone(&self.template.prompts),
        }));
        let (previous, latest) = {
            let mut inner = self.lock();
            let previous = inner.wired.replace(Arc::clone(&wired));
            (previous, inner.directory.clone())
        };
        // A folder chosen while this was building.
        if latest != directory {
            wired.directory(latest);
        }
        drop(previous);
    }

    /// New sessions open in `directory` from now on, on this agent and any
    /// that replaces it.
    pub fn directory(&self, directory: PathBuf) {
        let wired = {
            let mut inner = self.lock();
            inner.directory.clone_from(&directory);
            inner.wired.clone()
        };
        if let Some(wired) = wired {
            wired.directory(directory);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
