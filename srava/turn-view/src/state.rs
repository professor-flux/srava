//! What Turn View holds: every turn in flight, the latest begun and any
//! ended since, the one running and the prompt waiting behind it, and the
//! open questions. Pure.

use std::fmt;
use std::sync::Arc;

use srava_agent_link::{RequestId, RequestPermissionRequest};

use crate::contract::{ContentBlock, PermissionOptionId, SessionId, Turn, TurnId};

/// One session's turn, in the state it is in.
///
/// At most one running and one waiting, the waiting one a single slot:
/// a later prompt replacing a waiting one is the only thing this allows.
pub(crate) enum Slot {
    /// Its latest turn, which has ended.
    Idle(Turn),
    Running {
        turn: Turn,
    },
    /// Cancelled and not yet answered, with the prompt that cancelled it.
    Cancelling {
        turn: Turn,
        /// The session the waiting prompt is for.
        session: SessionId,
        waiting: Arc<[ContentBlock]>,
    },
}

impl Slot {
    pub(crate) const fn turn(&self) -> &Turn {
        match self {
            Self::Idle(turn) | Self::Running { turn, .. } | Self::Cancelling { turn, .. } => turn,
        }
    }

    /// The id of the turn the agent is still answering, if one is.
    pub(crate) const fn in_flight_id(&self) -> Option<TurnId> {
        match self {
            Self::Running { turn } | Self::Cancelling { turn, .. } => Some(turn.id),
            Self::Idle(_) => None,
        }
    }

    /// The turn the agent is still answering, if one is.
    pub(crate) const fn in_flight(&mut self) -> Option<&mut Turn> {
        match self {
            Self::Running { turn, .. } | Self::Cancelling { turn, .. } => Some(turn),
            Self::Idle(_) => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Session {
    /// `None` holds the latest prompt no session took.
    pub(crate) id: Option<SessionId>,
    pub(crate) slot: Slot,
}

/// A question put to a person and not yet answered.
pub(crate) struct Open {
    pub(crate) id: RequestId,
    pub(crate) turn: TurnId,
    pub(crate) request: Arc<RequestPermissionRequest>,
    pub(crate) offered: Vec<PermissionOptionId>,
}

/// Where the turn is and the waiting prompt's size, never its words: the
/// turn's own `Debug` already keeps to its shape.
impl fmt::Debug for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Idle(turn) => f.debug_tuple("Idle").field(turn).finish(),
            Self::Running { turn } => f.debug_struct("Running").field("turn", turn).finish(),
            Self::Cancelling {
                turn,
                session,
                waiting,
            } => f
                .debug_struct("Cancelling")
                .field("turn", turn)
                .field("session", session)
                .field("waiting", &waiting.len())
                .finish(),
        }
    }
}

/// The id and whom it concerns, never what it asks: a question carries a
/// tool's input.
impl fmt::Debug for Open {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Open")
            .field("id", &self.id)
            .field("turn", &self.turn)
            .field("session", &self.request.session_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub(crate) struct State {
    /// Each session with a turn in flight, the latest begun, and any that
    /// ended since it began, the most recently begun last.
    pub(crate) sessions: Vec<Session>,
    pub(crate) questions: Vec<Open>,
    pub(crate) next: u64,
}
