//! Agent Link, reduced to its one listener and the requests it is asked to send.

use core::fmt;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use agent_client_protocol_schema::v1::NewSessionResponse;
use srava_agent_link::{
    AgentLink, AgentResponse, ClientNotification, ClientRequest, Emit, Event, Reply, ReplyTo,
    RequestId, RequestPermissionResponse,
};

use crate::{Line, Recorder};

/// The replies to `session/new` a test has not yet answered, oldest first.
#[derive(Default)]
struct Opening(Mutex<VecDeque<ReplyTo>>);

impl fmt::Debug for Opening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opening").finish_non_exhaustive()
    }
}

/// Takes one listener, reports what a test says the agent did, and keeps
/// each request's method. Answers nothing on its own: a request's reply is
/// kept, and only a `session/new` can be answered, by [`Link::opens`].
#[derive(Debug, Default)]
pub struct Link {
    line: Line<Event>,
    requests: Recorder<String>,
    opened_in: Recorder<PathBuf>,
    answered: Recorder<RequestId>,
    opening: Opening,
}

impl Link {
    pub fn new() -> Self {
        Self::default()
    }

    /// The link reported `event`.
    pub fn report(&self, event: Event) {
        self.line.report(event);
    }

    /// The method of each request asked for, in order.
    pub fn requests(&self) -> Vec<String> {
        self.requests.seen()
    }

    /// The directory each `session/new` asked for, in order.
    pub fn opened_in(&self) -> Vec<PathBuf> {
        self.opened_in.seen()
    }

    /// The id of each question answered, in order.
    pub fn answered(&self) -> Vec<RequestId> {
        self.answered.seen()
    }

    /// The agent opened `session`, answering the oldest `session/new` not
    /// yet answered. Nothing to answer does nothing.
    pub fn opens(&self, session: &str) {
        let reply = self
            .opening
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        if let Some(reply) = reply {
            reply(Reply::Answered(Box::new(
                AgentResponse::NewSessionResponse(NewSessionResponse::new(session.to_owned())),
            )));
        }
    }
}

impl AgentLink for Link {
    fn start(&self, emit: Emit<Event>) {
        assert!(!self.line.is_connected(), "the link was started twice");
        self.line.connect(emit);
    }
    fn request(&self, request: ClientRequest, reply: ReplyTo) {
        self.requests.record(request.method().to_owned());
        if let ClientRequest::NewSessionRequest(new) = request {
            self.opened_in.record(new.cwd);
            self.opening
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(reply);
        }
    }
    fn notify(&self, _: ClientNotification) {}
    fn answer(&self, id: RequestId, _: RequestPermissionResponse) {
        self.answered.record(id);
    }
}
