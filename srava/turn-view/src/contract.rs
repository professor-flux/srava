//! The contracts Turn View owns (`turn-view/docs/design.md` §1): `Turns`,
//! which it provides, and `TurnScreen` and `QuestionScreen`, the ports it
//! is given to meet a person through.
//!
//! Everything a screen is shown is ACP's own types, Agent Link's `Raw` for what
//! this build cannot read, and `Failure`, why a turn failed.

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

pub use agent_client_protocol_schema::v1::{
    ContentBlock, ErrorCode, PermissionOptionId, SessionUpdate, StopReason,
};
pub use srava_agent_link::{Emit, Raw, RequestId, RequestPermissionRequest, SessionId};

/// Runs each turn in the session it is for.
pub trait Turns: Send + Sync {
    /// A prompt for `session`. Returns at once; what it comes to is shown.
    fn prompt(&self, session: SessionId, asked: Vec<ContentBlock>);
    /// A prompt no session could be opened for: never sent, shown failed
    /// with why.
    fn unsent(&self, asked: Vec<ContentBlock>, why: Unopened);
}

/// Where Turn View shows the turns.
pub trait TurnScreen: Send + Sync {
    /// Every turn in flight, the one most recently begun, and any that ended
    /// since it began, in the order they began: the whole list, on every
    /// change.
    fn show(&self, turns: Vec<Turn>);
}

/// Where Turn View puts the agent's questions to a person.
pub trait QuestionScreen: Send + Sync {
    /// Somewhere to report what a person did.
    fn start(&self, emit: Emit<Action>);
    /// Every open question, whole, on every change.
    fn show(&self, questions: Vec<Question>);
}

/// What a person did with a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Choose(RequestId, PermissionOptionId),
    /// Put away without choosing; answered `Cancelled`.
    Dismiss(RequestId),
}

/// A prompt sent in a session, and everything the agent sent for it.
#[derive(Clone, PartialEq)]
pub struct Turn {
    pub id: TurnId,
    /// The session it was sent in; none for a prompt no session could be
    /// opened for.
    pub session: Option<SessionId>,
    /// The prompt the turn answers.
    pub asked: Arc<[ContentBlock]>,
    /// What the agent sent for the turn, in the order it arrived.
    pub said: Log<Said>,
    pub state: TurnState,
}

impl fmt::Debug for Turn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Turn")
            .field("id", &self.id)
            .field("session", &self.session)
            .field("asked", &self.asked.len())
            .field("said", &self.said.len())
            .field("state", &self.state)
            .finish()
    }
}

/// Names one turn; minted when Turn View is given its prompt, never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnId(pub u64);

/// One thing the agent sent for a turn.
#[derive(Clone, PartialEq)]
pub enum Said {
    /// Boxed: an update is many times the size of anything else said.
    Update(Box<SessionUpdate>),
    /// What this build cannot read, as it arrived.
    Unnamed(Raw),
    /// The reply to the turn's prompt was a refusal, or read as something
    /// other than a prompt's answer: the agent's last word for the turn,
    /// worded the same privacy-safe way as the turn's own `state`.
    Failed(Failure),
}

impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Update(_) => f.write_str("Update"),
            Self::Unnamed(raw) => f.debug_tuple("Unnamed").field(raw).finish(),
            Self::Failed(why) => f.debug_tuple("Failed").field(why).finish(),
        }
    }
}

/// Where a turn is.
#[derive(Clone, PartialEq)]
pub enum TurnState {
    Running,
    /// A later prompt for the same session cancelled it.
    Superseded,
    /// The agent answered the prompt, saying how it stopped.
    Ended(StopReason),
    /// The prompt was refused, its answer could not be read, or it was
    /// never sent: why.
    Failed(Failure),
    AgentGone,
}

/// Why a turn failed.
#[derive(Clone, PartialEq)]
pub enum Failure {
    /// The agent refused the prompt: its code and message, never its data.
    Refused { code: ErrorCode, message: String },
    /// The agent answered, but not in a way this build can read.
    Unreadable,
    /// No session could be opened for the prompt, which was never sent: why.
    Unopened(Unopened),
    /// The agent stopped while the prompt waited behind a cancelled one; it
    /// was never sent.
    AgentStopped,
}

impl Failure {
    /// The one place a refusal is kept: its code and message, never its
    /// data, which is the agent's and may hold a person's words.
    pub(crate) fn refused(error: &srava_agent_link::link::Error) -> Self {
        Self::Refused {
            code: error.code,
            message: error.message.clone(),
        }
    }
}

/// The kind and a refusal's code, never its message: the agent's words.
impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, .. } => f
                .debug_struct("Refused")
                .field("code", &i32::from(*code))
                .finish_non_exhaustive(),
            Self::Unreadable => f.write_str("Unreadable"),
            Self::Unopened(why) => f.debug_tuple("Unopened").field(why).finish(),
            Self::AgentStopped => f.write_str("AgentStopped"),
        }
    }
}

/// Why no session could be opened for a prompt.
#[derive(Clone, PartialEq, Eq)]
pub enum Unopened {
    /// The agent refused `session/new`: its code and message, never its
    /// data.
    Refused { code: ErrorCode, message: String },
    /// The agent answered `session/new`, but with nothing naming a session.
    Unreadable,
    /// The agent has left, or never started.
    AgentGone,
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

impl fmt::Debug for TurnState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Running => f.write_str("Running"),
            Self::Superseded => f.write_str("Superseded"),
            Self::Ended(reason) => f.debug_tuple("Ended").field(reason).finish(),
            Self::Failed(why) => f.debug_tuple("Failed").field(why).finish(),
            Self::AgentGone => f.write_str("AgentGone"),
        }
    }
}

/// A question the agent asked, waiting for a person.
#[derive(Clone, PartialEq)]
pub struct Question {
    pub id: RequestId,
    /// The session that asks it.
    pub session: SessionId,
    pub request: Arc<RequestPermissionRequest>,
}

/// The id and whom it concerns, never what it asks: a question carries a
/// tool's input.
impl fmt::Debug for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Question")
            .field("id", &self.id)
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

/// A list that only grows, shared, and copied only when it grows while a
/// screen still holds it: the list is shown whole on every change, and copying
/// everything said in every turn on each one would cost more than the
/// change.
#[derive(Clone, PartialEq)]
pub struct Log<T>(Arc<Vec<T>>);

impl<T> Default for Log<T> {
    fn default() -> Self {
        Self(Arc::new(Vec::new()))
    }
}

impl<T: Clone> Log<T> {
    pub(crate) fn push(&mut self, item: T) {
        Arc::make_mut(&mut self.0).push(item);
    }
}

impl<T> FromIterator<T> for Log<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Self(Arc::new(items.into_iter().collect()))
    }
}

impl<T> Deref for Log<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T> fmt::Debug for Log<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Log({} items)", self.0.len())
    }
}
