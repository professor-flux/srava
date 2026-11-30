//! Builds Session Manager and Turn View on the link and connects every part
//! Launcher is given (`launcher/docs/design.md` §3, Connecting).

use core::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use srava_agent_link::AgentLink;
use srava_prompt_builder::Prompts;
use srava_session_manager::{ChosenSession, SessionManager, SessionsScreen};
use srava_turn_view::{QuestionScreen, TurnScreen, TurnView, Turns};

use crate::{Addresser, listen};

/// What `wire` connects: the one link, where a new session works, the
/// screens Session Manager and Turn View show, and Prompt Builder.
pub struct Parts {
    pub link: Arc<dyn AgentLink>,
    pub directory: PathBuf,
    pub sessions: Arc<dyn SessionsScreen>,
    pub cards: Arc<dyn TurnScreen>,
    pub questions: Arc<dyn QuestionScreen>,
    pub prompts: Arc<dyn Prompts>,
}

/// The type only: what the parts hold is a person's.
impl fmt::Debug for Parts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parts").finish_non_exhaustive()
    }
}

/// What `wire` built and connected. Every connection is weak, so whoever
/// holds this keeps Prompt Builder, the Addresser, and through it Session
/// Manager and Turn View.
#[must_use = "every connection is weak: dropping this disconnects the components"]
pub struct Wired {
    _prompts: Arc<dyn Prompts>,
    _addresser: Arc<Addresser>,
    sessions: Arc<SessionManager>,
}

impl fmt::Debug for Wired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Wired").finish_non_exhaustive()
    }
}

impl Wired {
    /// New sessions open in `directory` from now on (Session Manager's
    /// `directory`).
    pub fn directory(&self, directory: PathBuf) {
        self.sessions.directory(directory);
    }
}

/// Builds Session Manager and Turn View on `parts.link`, starts the link for
/// both, and connects Prompt Builder's prompts to Turn View through the
/// Addresser.
pub fn wire(parts: Parts) -> Wired {
    let sessions = SessionManager::new(Arc::clone(&parts.link), parts.sessions, parts.directory);
    let turns = TurnView::new(Arc::clone(&parts.link), parts.cards, parts.questions);
    listen(&*parts.link, &sessions, &turns);
    let addresser = Addresser::connect(
        &*parts.prompts,
        Arc::clone(&sessions) as Arc<dyn ChosenSession>,
        turns as Arc<dyn Turns>,
    );
    Wired {
        _prompts: parts.prompts,
        _addresser: addresser,
        sessions,
    }
}
