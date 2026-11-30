//! The contracts Session Manager owns (`session-manager/docs/design.md` §1):
//! `ChosenSession`, which it provides, and `SessionsScreen`, the port it is
//! given to meet a person through.
//!
//! Everything a panel shows is ACP's own types but the few words srava
//! writes: why a list failed, and why a request was refused.

use std::fmt;
use std::sync::Arc;

use agent_client_protocol_schema::MaybeUndefined;
pub use agent_client_protocol_schema::v1::{
    ErrorCode, SessionInfo, SessionInfoUpdate, SessionUpdate,
};
pub use srava_agent_link::{Emit, SessionId};

/// Which session is current.
pub trait ChosenSession: Send + Sync {
    /// Reports the current session at once, then every change. `None` is no
    /// session current.
    fn watch(&self, listener: Emit<Option<SessionId>>);
    /// Opens a new session when none is current, which becomes current;
    /// with one current, does nothing. It ends in one report, shared with
    /// every `ensure` made while it waits: `watch` reporting a session
    /// current, or `unopened` saying why none could be opened.
    fn ensure(&self);
    /// Why a wait for a session ended with none opened. A wait begins with
    /// an `ensure` made with none current, and every `ensure` made before it
    /// ends joins it; it is told once per wait that ends that way, never
    /// when a session opened. Not told if a later wait has begun by the
    /// time it is delivered: the later one's report answers both.
    fn unopened(&self, listener: Emit<Unopened>);
}

/// Why no session could be opened for an `ensure`.
#[derive(Clone, PartialEq, Eq)]
pub enum Unopened {
    /// The agent refused `session/new`: its code and message, never its
    /// data, which is the agent's and may hold a person's words.
    Refused { code: ErrorCode, message: String },
    /// The agent answered `session/new`, but with nothing naming a session.
    Unreadable,
    /// The agent has left, or never started.
    AgentGone,
}

impl Unopened {
    /// The one place a refusal is kept: its code and message, never its data.
    pub(crate) fn refused(error: &srava_agent_link::link::Error) -> Self {
        Self::Refused {
            code: error.code,
            message: error.message.clone(),
        }
    }
}

/// The kind and a refusal's code, never its message: the agent's words.
impl fmt::Debug for Unopened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, .. } => f
                .debug_struct("Refused")
                .field("code", &i32::from(*code))
                .finish_non_exhaustive(),
            Self::Unreadable => f.write_str("Unreadable"),
            Self::AgentGone => f.write_str("AgentGone"),
        }
    }
}

/// Where Session Manager meets a person.
pub trait SessionsScreen: Send + Sync {
    /// Somewhere to report what a person did.
    fn start(&self, emit: Emit<Action>);
    /// The whole panel, on every change.
    fn show(&self, panel: Panel);
}

/// What a person did on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    List,
    /// Ask for the next page of the listing, appended to what is held.
    More,
    New,
    Load(SessionId),
    Resume(SessionId),
    Close(SessionId),
    Choose(SessionId),
}

/// Everything the screen shows, whole.
#[derive(Clone, PartialEq)]
pub struct Panel {
    pub listing: Listing,
    pub open: Vec<Open>,
    pub current: Option<SessionId>,
    /// The sessions whose `session/load` is out, in the order sent.
    pub loading: Vec<SessionId>,
    /// A request is out and its answer has not come.
    pub asking: bool,
    /// Why the last thing a person asked for was refused.
    pub refused: Option<String>,
}

/// The shape and the sessions it names, never a title or a refusal:
/// those are the agent's words, and may be a person's.
impl fmt::Debug for Panel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Panel")
            .field("listing", &self.listing)
            .field("open", &self.open)
            .field("current", &self.current)
            .field("loading", &self.loading)
            .field("asking", &self.asking)
            .field("refused", &self.refused.is_some())
            .finish()
    }
}

/// The agent's sessions as last asked for.
#[derive(Clone, PartialEq)]
pub enum Listing {
    Unasked,
    /// The sessions shown, and whether the agent listed more than are shown.
    Listed(Vec<SessionInfo>, bool),
    /// Why they could not be listed.
    Failed(String),
}

impl fmt::Debug for Listing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unasked => f.write_str("Unasked"),
            Self::Listed(sessions, more) => f
                .debug_struct("Listed")
                .field("sessions", &sessions.len())
                .field("more", more)
                .finish(),
            Self::Failed(_) => f.debug_struct("Failed").finish_non_exhaustive(),
        }
    }
}

/// A session the agent holds open, and what it has said of it: each field
/// of its `session_info_update`s as last set, the replay's included; and,
/// for one loaded, the conversation as the agent replayed it.
#[derive(Clone, PartialEq)]
pub struct Open {
    pub id: SessionId,
    pub info: SessionInfoUpdate,
    /// Every update the agent sent for the session while its `session/load`
    /// was out, in the order sent: the conversation so far, as the agent
    /// tells it. Empty for a session opened new or resumed, which the agent
    /// does not replay.
    pub replay: Arc<[SessionUpdate]>,
}

/// The session and whether it is titled, never the title: the agent's text.
impl fmt::Debug for Open {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Open")
            .field("id", &self.id)
            .field(
                "titled",
                &matches!(self.info.title, MaybeUndefined::Value(_)),
            )
            .field("replay", &self.replay.len())
            .finish_non_exhaustive()
    }
}
