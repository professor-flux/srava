//! What the answer card is told the agent sent.
//!
//! The protocol's own types are the schema's, imported where they are used
//! rather than restated. What this module adds is only what the schema
//! cannot supply: the shape that lets a message the schema does not name
//! still arrive, as the answer card is told it.
//!
//! Nothing here describes a message. A type in this file that starts carrying
//! protocol fields is a transcription, and the fidelity rule exists to stop
//! that.

use std::fmt;

use agent_client_protocol_schema::v1::SessionUpdate;

/// Anything the agent sends: message chunks, thoughts, tool calls, plans,
/// usage — and kinds this build has no name for.
///
/// `SessionUpdate` is `#[non_exhaustive]`, which stops a newer variant from
/// breaking a `match` at compile time. It does not stop a newer variant from
/// failing to parse at run time, and a message that fails to parse is a
/// message that was dropped — which is exactly what "nothing is dropped" forbids. `Unnamed` is
/// where such a message arrives instead, carrying what was actually received
/// so that a surface can show it plainly.
#[derive(Clone, PartialEq)]
pub enum AgentEvent {
    /// A kind this build of the schema names.
    ///
    /// Boxed because `SessionUpdate` is much the larger of the two, and every
    /// effect carrying an `AgentEvent` would otherwise be sized for it.
    Named(Box<SessionUpdate>),
    /// Anything else the agent sent, kept as text.
    ///
    /// A session update in a shape this build cannot name is one. So is
    /// how a turn stopped, and a request this client refused. Never
    /// dropped, never guessed at.
    Unnamed(Unrecognised),
    /// Something the agent said about the session rather than about
    /// anything a person asked.
    ///
    /// Its capabilities, the session it opened, the modes and models it
    /// offers, a token count. This reaches a surface like everything else,
    /// but a surface may show it somewhere other than its face — a menu of
    /// permission modes is not an answer, and drawing it over one costs a
    /// person the thing they actually asked for.
    ///
    /// Distinguished here, by the adapter that knows what it requested,
    /// rather than downstream by guessing from the shape of some JSON.
    Bookkeeping(Unrecognised),
}

/// What the agent sent, never its content: `Named` carries the schema's own
/// type, which is not this crate's to print safely, and `Unnamed`/
/// `Bookkeeping` delegate to `Unrecognised`'s own `Debug`.
impl fmt::Debug for AgentEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(_) => f.write_str("Named(..)"),
            Self::Unnamed(inner) => f.debug_tuple("Unnamed").field(inner).finish(),
            Self::Bookkeeping(inner) => f.debug_tuple("Bookkeeping").field(inner).finish(),
        }
    }
}

/// Something the agent sent, kept as the text of it.
///
/// Held as the text that was received rather than as a parsed value, because
/// nothing here has a use for the structure: it is carried to a surface and
/// never looked inside. A parser here would be a dependency bought for a
/// question this layer does not ask.
#[derive(Clone, PartialEq, Eq)]
pub struct Unrecognised(String);

impl fmt::Debug for Unrecognised {
    /// The length, never the text: what an agent sent can carry a tool's
    /// input or the signed-in account, and `Debug` is how it would reach a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Unrecognised({} bytes)", self.0.len())
    }
}

impl Unrecognised {
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The values a test of the answer card builds, one of each kind of
/// message the card is told.
#[cfg(test)]
pub(crate) mod fixtures {
    use agent_client_protocol_schema::v1::{ContentChunk, SessionUpdate};

    use super::{AgentEvent, Unrecognised};

    /// A message in a shape this build of the schema names.
    pub(crate) fn named() -> AgentEvent {
        AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(
            ContentChunk::new("here is what I found".into()),
        )))
    }

    /// A message in a shape it does not, kept as it arrived.
    pub(crate) fn unnamed() -> AgentEvent {
        AgentEvent::Unnamed(Unrecognised::new(
            r#"{"sessionUpdate":"something_this_build_has_never_heard_of"}"#,
        ))
    }
}

#[cfg(test)]
mod tests {
    use agent_client_protocol_schema::v1::{ContentBlock, ContentChunk, SessionUpdate};

    use super::AgentEvent;

    fn chunk(words: &str) -> SessionUpdate {
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    /// What the agent sent is never in `Debug`: only that a message arrived.
    #[test]
    fn private_an_agent_event_never_prints_what_the_agent_sent() {
        let event = AgentEvent::Named(Box::new(chunk("PRIVATE")));
        assert!(!format!("{event:?}").contains("PRIVATE"));
    }
}
