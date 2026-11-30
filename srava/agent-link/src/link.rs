//! The contract Agent Link owns (`agent-link/docs/design.md` §1).
//!
//! Everything here is ACP v1's own types but [`Raw`], the one thing ACP has
//! no type for: a message this build's schema cannot read.

use std::fmt;
use std::sync::Arc;

pub use agent_client_protocol::schema::v1::{
    AgentResponse, ClientNotification, ClientRequest, Error, InitializeResponse,
    RequestPermissionRequest, RequestPermissionResponse, SessionId, SessionNotification,
};
pub use agent_client_protocol_schema::rpc::RequestId;

/// How Agent Link hands something on. Never called while this crate holds a
/// lock the call could reach back through.
pub type Emit<T> = Arc<dyn Fn(T) + Send + Sync>;

/// Where one request's [`Reply`] goes. Called exactly once.
pub type ReplyTo = Box<dyn FnOnce(Reply) + Send>;

/// ACP v1 between srava and one agent process.
pub trait AgentLink: Send + Sync {
    /// Somewhere to report every [`Event`]. What arrived before is delivered
    /// first, in the order it arrived.
    fn start(&self, emit: Emit<Event>);
    /// Sends `request`; its one [`Reply`] goes to `reply`.
    fn request(&self, request: ClientRequest, reply: ReplyTo);
    fn notify(&self, notification: ClientNotification);
    /// The response to an [`Event::Asked`], under its id. A second for the
    /// same id is ignored.
    fn answer(&self, id: RequestId, response: RequestPermissionResponse);
}

#[derive(Clone)]
pub enum Event {
    /// The agent answered `initialize`; its capabilities are in the answer.
    Ready(Box<InitializeResponse>),
    Updated(Box<SessionNotification>),
    Asked(RequestId, Box<RequestPermissionRequest>),
    /// Something this build cannot read, or a request srava does not
    /// support, with the session it names if it names one.
    Unnamed(Option<SessionId>, Raw),
    /// The connection closed, or never opened; nothing more will arrive.
    Left,
}

#[derive(Clone)]
pub enum Reply {
    Answered(Box<AgentResponse>),
    Refused(Error),
    /// An answer this build cannot read.
    Unnamed(Raw),
    /// The agent left before answering.
    Unanswered,
}

impl fmt::Debug for Event {
    /// The kind and whom it concerns, never what the agent said: an update
    /// or a question can carry a tool's input or the signed-in account.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready(_) => f.write_str("Ready"),
            Self::Updated(notification) => f
                .debug_struct("Updated")
                .field("session", &notification.session_id)
                .finish_non_exhaustive(),
            Self::Asked(id, request) => f
                .debug_struct("Asked")
                .field("id", id)
                .field("session", &request.session_id)
                .finish_non_exhaustive(),
            Self::Unnamed(session, raw) => f
                .debug_struct("Unnamed")
                .field("session", session)
                .field("raw", raw)
                .finish(),
            Self::Left => f.write_str("Left"),
        }
    }
}

impl fmt::Debug for Reply {
    /// The kind, and for a refusal its code, never its message or data: the
    /// library fills those with what failed to parse.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Answered(_) => f.write_str("Answered"),
            Self::Refused(error) => f
                .debug_struct("Refused")
                .field("code", &error.code)
                .finish_non_exhaustive(),
            Self::Unnamed(raw) => f.debug_tuple("Unnamed").field(raw).finish(),
            Self::Unanswered => f.write_str("Unanswered"),
        }
    }
}

/// A message as it arrived: its method, and its parameters or result.
#[derive(Clone, PartialEq)]
pub struct Raw {
    method: String,
    body: serde_json::Value,
}

impl Raw {
    pub fn new(method: impl Into<String>, body: serde_json::Value) -> Self {
        Self {
            method: method.into(),
            body,
        }
    }

    pub fn method(&self) -> &str {
        &self.method
    }

    pub fn body(&self) -> &serde_json::Value {
        &self.body
    }
}

impl fmt::Debug for Raw {
    /// The method and the size, never the body: it can carry a tool's input
    /// or the signed-in account.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Raw")
            .field("method", &self.method)
            .field("bytes", &self.body.to_string().len())
            .finish()
    }
}
