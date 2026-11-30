//! What arrives, named, and what leaves, written. Pure, so every rule here
//! is a test with no agent.

use agent_client_protocol::schema::v1::SessionNotification;
use agent_client_protocol::{JsonRpcMessage as _, JsonRpcResponse as _, UntypedMessage};

use crate::link::{
    AgentResponse, ClientNotification, ClientRequest, Error, Event, Raw, Reply, SessionId,
};
use crate::loggable;

/// A notification, named if this build's schema can, kept raw if not.
pub(crate) fn name(message: &UntypedMessage) -> Event {
    if SessionNotification::matches_method(message.method()) {
        match SessionNotification::parse_message(message.method(), message.params()) {
            Ok(notification) => return Event::Updated(Box::new(notification)),
            Err(error) => {
                tracing::debug!(error = %loggable(&error), "a session update this build cannot name");
            }
        }
    }
    unnamed(message)
}

/// A message kept as it arrived, with the session it names.
pub(crate) fn unnamed(message: &UntypedMessage) -> Event {
    Event::Unnamed(session_named(message), raw(message))
}

/// The session a message names, if it names one.
///
/// Read from the parameters rather than from a parsed type, so that a
/// message this build cannot name still says which session it is about.
pub(crate) fn session_named(message: &UntypedMessage) -> Option<SessionId> {
    message
        .params()
        .get("sessionId")?
        .as_str()
        .map(SessionId::new)
}

/// The message exactly as it arrived.
pub(crate) fn raw(message: &UntypedMessage) -> Raw {
    Raw::new(message.method(), message.params().clone())
}

/// A request as method and params.
///
/// The schema's unions are `#[serde(untagged)]`, so serializing one yields
/// the inner request's own object, and `method()` supplies the name that
/// belongs beside it. One function for every variant: no method is named on
/// this side of the boundary.
pub(crate) fn untyped_request(request: &ClientRequest) -> Result<UntypedMessage, Error> {
    UntypedMessage::new(request.method(), request)
}

/// The same, for a notification.
pub(crate) fn untyped_notification(
    notification: &ClientNotification,
) -> Result<UntypedMessage, Error> {
    UntypedMessage::new(notification.method(), notification)
}

/// What the answer to a request for `method` came to.
///
/// Read by the method it answers, because the schema's response union is
/// untagged and an empty object would read as the first variant that
/// accepts one.
pub(crate) fn reply(method: &str, answer: Result<serde_json::Value, Error>) -> Reply {
    match answer {
        Ok(value) => match AgentResponse::from_value(method, value.clone()) {
            Ok(response) => Reply::Answered(Box::new(response)),
            Err(error) => {
                tracing::debug!(error = %loggable(&error), "an answer this build cannot read");
                Reply::Unnamed(Raw::new(method, value))
            }
        },
        Err(error) if agent_client_protocol::is_incoming_transport_closed(&error) => {
            Reply::Unanswered
        }
        Err(error) => Reply::Refused(error),
    }
}
