//! Agent Link: ACP v1 between srava and one agent process
//! (`agent-link/docs/design.md`).
//!
//! One client, not one per agent: the protocol exists precisely so the thing
//! on the other end is interchangeable. Which agent answers is configuration.
//!
//! This is the only place that knows a wire format, and it carries three
//! obligations nothing above it can enforce:
//!
//! - **Parse permissively.** A kind the schema does not name arrives as an
//!   unnamed thing and is passed on. It is never a parse error, and it never
//!   prevents the rest of a message from arriving.
//! - **Keep the order.** What the agent said before it answered a request is
//!   reported before that answer.
//! - **Never deadlock.** A large message being sent must not block the
//!   reading of what is arriving, or a large request will stall against a
//!   peer whose own output has filled.
//!
//! The first obligation is why every message is taken untyped. The library's
//! own typed handlers drop a notification they cannot parse, with a log line
//! nobody reads — so this client asks for every notification and every
//! request as method and raw parameters, and does its own naming.
//!
//! The second is why this client reports on the spot rather than from a task
//! of its own. The library dispatches what arrives in the order it arrived;
//! handing a report to `spawn` — documented as unordered — puts it back in
//! wherever the executor pleases, and an answer then routinely overtakes the
//! words that came before it.
//!
//! The third is the library's: its outgoing and incoming actors are separate
//! tasks over an unbounded queue, so a send never waits on a read.

#![forbid(unsafe_code)]

pub mod link;
mod naming;
mod select;

pub use link::{
    AgentLink, AgentResponse, ClientNotification, ClientRequest, Emit, Event, InitializeResponse,
    Raw, Reply, ReplyTo, RequestId, RequestPermissionRequest, RequestPermissionResponse, SessionId,
    SessionNotification,
};
pub use select::{UnknownAgent, agent};

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::schema::v1::{InitializeRequest, RequestPermissionOutcome};
use agent_client_protocol::{
    Agent, ConnectTo, ConnectionTo, Dispatch, JsonRpcMessage as _, Responder, UntypedMessage,
};
use futures::future::{AbortHandle, abortable};

use crate::naming::{name, reply, unnamed, untyped_notification, untyped_request};

/// The agent could not be reached: the connection could not be opened, or
/// the agent refused to initialise.
#[derive(thiserror::Error)]
pub struct Unreachable(#[source] agent_client_protocol::Error);

// `Display` and `Debug` are written by hand, through `loggable`, rather than
// derived: a derived one would print the cause through its own `Display` or
// `Debug`, which the library fills with the whole message that failed to
// parse (`loggable`'s doc).
impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the agent could not be reached: {}", loggable(&self.0))
    }
}

impl std::fmt::Debug for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Unreachable")
            .field(&loggable(&self.0))
            .finish()
    }
}

/// What a protocol error may say in a log: its code and its message.
///
/// Never its `data`. The library fills that with the whole message that
/// failed to parse — a tool's input, a file's contents, a session update
/// carrying the signed-in account — and `Debug` prints it.
pub(crate) fn loggable(error: &agent_client_protocol::Error) -> String {
    format!("{:?}: {}", error.code, error.message)
}

/// Somewhere to report, or what arrived before there was one.
///
/// The buffer is unbounded on purpose: it holds only what the agent sends
/// between connecting and `start`, which is a handful of messages at
/// start-up, and a bound would have to drop one.
///
/// The three live behind one lock because deciding between them has to be
/// atomic: a `report` that checked and found nowhere to report, then lost
/// the scheduler to `start`, must still see its own event flushed.
///
/// `Flushing` is `start` still delivering what was buffered before it ran.
/// A `report` that arrives mid-flush queues behind whatever `start` has not
/// yet delivered, rather than emitting straight past it.
enum Reporting {
    Buffering(Vec<Event>),
    Flushing(Emit<Event>, Vec<Event>),
    Started(Emit<Event>),
}

impl Default for Reporting {
    fn default() -> Self {
        Self::Buffering(Vec::new())
    }
}

/// Requests sent and not yet answered, in the order they were sent.
///
/// Whoever takes a request's entry out is the one who replies to it, so a
/// request is replied to exactly once however its answer and the agent's
/// leaving race.
///
/// Closed by the agent leaving, under the same lock that empties it: a
/// request entering after that is turned away rather than left where
/// nothing will ever take it out.
#[derive(Default)]
struct Pending {
    next: u64,
    waiting: BTreeMap<u64, ReplyTo>,
    closed: bool,
}

impl Pending {
    /// The request's key, or its reply back when nothing will answer it.
    fn wait(&mut self, reply_to: ReplyTo) -> Result<u64, ReplyTo> {
        if self.closed {
            return Err(reply_to);
        }
        let key = self.next;
        self.next += 1;
        self.waiting.insert(key, reply_to);
        Ok(key)
    }

    /// Everything still waiting, and nothing more to come.
    fn close(&mut self) -> BTreeMap<u64, ReplyTo> {
        self.closed = true;
        std::mem::take(&mut self.waiting)
    }
}

/// Enters a request to be replied to, returning its key; replies
/// `Unanswered` at once, with no lock held, when the agent has left.
fn enter(pending: &Mutex<Pending>, reply_to: ReplyTo) -> Option<u64> {
    let entered = pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .wait(reply_to);
    match entered {
        Ok(key) => Some(key),
        Err(reply_to) => {
            reply_to(Reply::Unanswered);
            None
        }
    }
}

/// Where the connection is in its one life.
#[derive(Default)]
enum Connection {
    /// The agent has not yet answered `initialize`.
    #[default]
    NotReady,
    Open(ConnectionTo<Agent>),
    /// The agent has left; nothing more will arrive. Whether `Ready` was
    /// reported is captured here, at the moment of leaving: read later, the
    /// state this replaced is gone, so `was_ready` could not otherwise tell
    /// a `Ready` that came before this `Left` from one that never came.
    Left {
        ready: bool,
    },
}

fn take(pending: &Mutex<Pending>, key: u64) -> Option<ReplyTo> {
    pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .waiting
        .remove(&key)
}

/// The protocol client. One per process, one connection.
///
/// Construct it, hand it on as an [`AgentLink`], then drive [`Client::run`]
/// on an executor: `start` gives it somewhere to report, and `run` gives it
/// a connection to report from.
///
/// It holds no session: every message that concerns one names it.
#[derive(Default)]
pub struct Client {
    reporting: Mutex<Reporting>,
    connection: Mutex<Connection>,
    /// Permission requests reported and not yet answered, by the identifier
    /// the agent asked with.
    asked: Mutex<HashMap<RequestId, Responder<RequestPermissionResponse>>>,
    pending: Arc<Mutex<Pending>>,
    /// Ends the connection future held by `run`, once it has one.
    abort: Mutex<Option<AbortHandle>>,
    /// Set by `stop`, so that a `run` that starts after it does not start.
    stopped: AtomicBool,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field(
                "connection",
                &match *self
                    .connection
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                {
                    Connection::NotReady => "not ready",
                    Connection::Open(_) => "open",
                    Connection::Left { .. } => "left",
                },
            )
            .field(
                "asked",
                &self
                    .asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .len(),
            )
            .field(
                "pending",
                &self
                    .pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .waiting
                    .len(),
            )
            .finish_non_exhaustive()
    }
}

impl Client {
    pub fn new() -> Self {
        Self::default()
    }

    /// The connection, if it is open; otherwise whether the agent has left.
    fn connection(&self) -> Result<ConnectionTo<Agent>, bool> {
        match &*self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            Connection::Open(connection) => Ok(connection.clone()),
            Connection::NotReady => Err(false),
            Connection::Left { .. } => Err(true),
        }
    }

    /// Reports on the spot once there is somewhere to report to, having
    /// released every lock this client holds; held instead when there is
    /// not yet, so that `start` finds it rather than a gap.
    ///
    /// Reporting on the spot, rather than from a task of its own, is what
    /// keeps the order: the library dispatches incoming messages in the order
    /// they arrived, and a report deferred onto a task rejoins that order
    /// wherever the executor happens to put it.
    fn report(&self, event: Event) {
        // Once the agent has left, `Left` is the last thing said: a message
        // that arrives after it is dropped. An event past this check when
        // another thread calls `stop` can still follow `Left`: the emit
        // below holds no lock, so that a listener may call back in
        // (`docs/design.md` §4).
        if !matches!(event, Event::Left) && self.has_left() {
            return;
        }
        let mut reporting = self
            .reporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match &mut *reporting {
            Reporting::Started(emit) => {
                let emit = emit.clone();
                drop(reporting);
                emit(event);
            }
            Reporting::Buffering(buffered) | Reporting::Flushing(_, buffered) => {
                buffered.push(event);
            }
        }
    }

    /// Connects and initialises, reports [`Event::Ready`], then serves the
    /// connection until the agent closes it.
    ///
    /// # Errors
    ///
    /// [`Unreachable`] when the agent cannot be reached, or refuses to
    /// initialise; `Left` is reported first. A connection that closes later
    /// is not an error here: it is reported as [`Event::Left`].
    pub async fn run(
        self: Arc<Self>,
        agent: impl ConnectTo<agent_client_protocol::Client> + 'static,
    ) -> Result<(), Unreachable> {
        let receiving = Arc::clone(&self);
        let closing = Arc::clone(&self);
        let serving = Arc::clone(&self);

        let (connecting, abort) = abortable(
            agent_client_protocol::Client
                .builder()
                .name("srava")
                .on_receive_dispatch(
                    async move |dispatch: Dispatch, _cx| {
                        receiving.receive(dispatch);
                        Ok(())
                    },
                    agent_client_protocol::on_receive_dispatch!(),
                )
                .on_close(async move |_cx| {
                    closing.left();
                    Ok(())
                })
                .connect_with(agent, async move |connection| {
                    let initialised = connection
                        .send_request(InitializeRequest::new(ProtocolVersion::V1))
                        .block_task()
                        .await?;
                    // Stored before it is reported: whoever hears `Ready` may
                    // answer it with a request at once, from a thread of its own.
                    {
                        let mut state = serving
                            .connection
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner);
                        if !matches!(*state, Connection::NotReady) {
                            return Ok(());
                        }
                        *state = Connection::Open(connection.clone());
                    }
                    serving.report(Event::Ready(Box::new(initialised)));

                    connection.incoming_closed().await;
                    Ok(())
                }),
        );
        // Stored before `stopped` is read, and `stop` sets `stopped` before
        // it takes the handle: whichever comes second sees the other.
        *self.abort.lock().unwrap_or_else(PoisonError::into_inner) = Some(abort.clone());
        if self.stopped.load(Ordering::SeqCst) {
            abort.abort();
        }
        // Dropping the connection future drops the library's `ChildGuard`,
        // which kills the agent's process group. An aborted connection is
        // not a failure of the agent, whatever it had reached.
        let Ok(served) = connecting.await else {
            self.left();
            return Ok(());
        };
        // The library reports a close only when the agent ends the stream.
        // A connection that ended any other way — a transport that failed
        // while writing, or an agent that never started — ends here, and is
        // the agent leaving all the same: `Left` is the last event either
        // way (`agent-link/docs/design.md` §2).
        //
        // `left` runs first: whether `Ready` was ever reported is settled
        // there, at the moment the connection actually leaves, and kept in
        // `Connection::Left`. Reading it any other way races a `left` that
        // the library's own `on_close` may already be running concurrently
        // — the close arriving before this `connect_with` call unwinds from
        // a failed `initialize` must still see whatever `left` decided, not
        // a state `left` has since overwritten.
        self.left();
        let was_ready = self.was_ready();
        if was_ready && let Err(error) = &served {
            tracing::warn!(error = %loggable(error), "the connection to the agent failed");
        }
        if was_ready {
            return Ok(());
        }
        served.map_err(Unreachable)
    }

    /// Ends the agent: the connection is dropped, which kills the agent's
    /// process tree, and `Left` is reported. Whatever was waiting on an
    /// answer is told `Unanswered` first. Ending twice, or before `run`, is
    /// the same: a `run` that comes after returns at once.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(abort) = self
            .abort
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            abort.abort();
        }
        self.left();
    }

    /// Whether the agent has left: `Left` is decided, or is about to be told.
    fn has_left(&self) -> bool {
        matches!(
            *self
                .connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            Connection::Left { .. }
        )
    }

    /// Whether `Ready` was reported: kept in `Connection::Left` from the
    /// moment leaving was decided, since the state it replaced is gone by
    /// the time anything asks.
    fn was_ready(&self) -> bool {
        match *self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
        {
            Connection::NotReady => false,
            Connection::Open(_) => true,
            Connection::Left { ready } => ready,
        }
    }

    /// Everything the agent sends, whether or not this build can name it.
    fn receive(&self, dispatch: Dispatch) {
        match dispatch {
            Dispatch::Notification(message) => self.report(name(&message)),
            Dispatch::Request(message, responder) => self.asked(&message, responder),
            // A response to something this client sent. The library routes
            // it to the request that is waiting on it.
            Dispatch::Response(result, router) => {
                if let Err(error) = router.route_with_result(result) {
                    tracing::debug!(error = %loggable(&error), "a response had nobody waiting for it");
                }
            }
        }
    }

    /// A request from the agent. A permission request is reported to be
    /// answered; anything else is answered here — leaving it unanswered
    /// would leave both sides waiting — and reported, because it was sent.
    fn asked(&self, message: &UntypedMessage, responder: Responder) {
        if RequestPermissionRequest::matches_method(message.method()) {
            match RequestPermissionRequest::parse_message(message.method(), message.params()) {
                Ok(request) => {
                    let id = responder.id().clone();
                    // Checked with the map held: `left` clears it after it
                    // has decided, so a question is either cleared with the
                    // rest or refused here, never kept for a person who is
                    // no longer asked.
                    let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
                    if self.has_left() {
                        drop(asked);
                        let refused =
                            RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
                        if let Err(error) = responder.cast().respond(refused) {
                            tracing::debug!(error = %loggable(&error), "the refusal could not be sent");
                        }
                        return;
                    }
                    asked.insert(id.clone(), responder.cast());
                    drop(asked);
                    self.report(Event::Asked(id, Box::new(request)));
                }
                // A request that cannot be read is not put to a person, and
                // is not left hanging: it is refused, never approved.
                Err(error) => {
                    tracing::warn!(error = %loggable(&error), "a permission request could not be read");
                    let refused =
                        RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
                    if let Err(error) = responder.cast().respond(refused) {
                        tracing::debug!(error = %loggable(&error), "the refusal could not be sent");
                    }
                    self.report(unnamed(message));
                }
            }
        } else {
            let method = message.method().to_owned();
            if let Err(error) = responder
                .respond_with_error(agent_client_protocol::Error::method_not_found().data(method))
            {
                tracing::debug!(error = %loggable(&error), "the refusal could not be sent");
            }
            self.report(unnamed(message));
        }
    }

    /// The connection closed. A permission request still asked has nobody to
    /// answer it now, and a request still waiting will never be answered.
    ///
    /// Reported once: the library's close and `run` ending can both say so.
    fn left(&self) {
        {
            let mut state = self
                .connection
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if matches!(*state, Connection::Left { .. }) {
                return;
            }
            let ready = matches!(*state, Connection::Open(_));
            *state = Connection::Left { ready };
        }
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let waiting = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        for reply in waiting.into_values() {
            reply(Reply::Unanswered);
        }
        self.report(Event::Left);
    }

    /// No agent could be launched, so `run` will never be called: reported
    /// as the agent leaving, once, so whoever waits on it is told.
    pub fn not_launched(&self) {
        self.left();
    }
}

impl AgentLink for Client {
    /// Gives this client somewhere to report, and flushes what arrived
    /// before it had one — in the order it arrived, including anything that
    /// arrives while the flush is still going.
    ///
    /// The flush runs a lock at a time, never across an `emit` call: holding
    /// the lock while calling `emit` would deadlock against a listener that
    /// calls back into this client from inside its own callback. So
    /// `Started` is not installed until a round finds nothing left to take:
    /// each round takes the whole queue, drops the lock, emits it in order,
    /// then loops back for whatever arrived meanwhile.
    fn start(&self, emit: Emit<Event>) {
        {
            let mut reporting = self
                .reporting
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let buffered = match &mut *reporting {
                Reporting::Buffering(buffered) => std::mem::take(buffered),
                // `start` called more than once: nothing from an earlier
                // `Emit` is owed a flush under the later one.
                Reporting::Flushing(..) | Reporting::Started(_) => Vec::new(),
            };
            *reporting = Reporting::Flushing(emit.clone(), buffered);
        }
        loop {
            let mut reporting = self
                .reporting
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Reporting::Flushing(current, buffered) = &mut *reporting else {
                // Another `start` call finished the flush first.
                return;
            };
            if buffered.is_empty() {
                *reporting = Reporting::Started(current.clone());
                return;
            }
            let batch = std::mem::take(buffered);
            drop(reporting);
            for event in batch {
                emit(event);
            }
        }
    }

    fn request(&self, request: ClientRequest, reply_to: ReplyTo) {
        let connection = match self.connection() {
            Ok(connection) => connection,
            // Nothing the agent could answer is coming.
            Err(true) => {
                reply_to(Reply::Unanswered);
                return;
            }
            Err(false) => {
                reply_to(Reply::Refused(
                    agent_client_protocol::Error::internal_error().data("the agent is not ready"),
                ));
                return;
            }
        };
        let method = request.method().to_owned();
        let message = match untyped_request(&request) {
            Ok(message) => message,
            Err(error) => {
                tracing::warn!(error = %loggable(&error), "a request could not be written out");
                reply_to(Reply::Refused(error));
                return;
            }
        };

        let Some(key) = enter(&self.pending, reply_to) else {
            return;
        };
        let sent = connection.send_request(message);
        let pending = Arc::clone(&self.pending);
        let spawned = connection.spawn(async move {
            let answer = sent.block_task().await;
            if let Some(reply_to) = take(&pending, key) {
                reply_to(reply(&method, answer));
            }
            Ok(())
        });
        if spawned.is_err()
            && let Some(reply_to) = take(&self.pending, key)
        {
            reply_to(Reply::Unanswered);
        }
    }

    fn notify(&self, notification: ClientNotification) {
        let Ok(connection) = self.connection() else {
            tracing::warn!(
                method = notification.method(),
                "a notification was sent with no connection open"
            );
            return;
        };
        match untyped_notification(&notification) {
            Ok(message) => {
                if let Err(error) = connection.send_notification(message) {
                    tracing::debug!(error = %loggable(&error), "a notification could not be sent");
                }
            }
            Err(error) => {
                tracing::warn!(error = %loggable(&error), "a notification could not be written out");
            }
        }
    }

    fn answer(&self, id: RequestId, response: RequestPermissionResponse) {
        let responder = self
            .asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        if let Some(responder) = responder {
            if let Err(error) = responder.respond(response) {
                tracing::debug!(error = %loggable(&error), "the answer could not be sent");
            }
        } else {
            tracing::warn!(?id, "an answer arrived for a request nobody is waiting on");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use agent_client_protocol::schema::v1::{
        CancelNotification, SetSessionModeRequest, StopReason,
    };

    /// Once stopped, later events from the agent's thread reach nobody.
    #[test]
    fn nothing_is_reported_after_left() {
        let client = Client::new();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&heard);
        client.start(Arc::new(move |event| {
            record
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(matches!(event, Event::Left));
        }));

        client.report(Event::Ready(Box::new(InitializeResponse::new(
            ProtocolVersion::V1,
        ))));
        client.stop();
        client.report(Event::Ready(Box::new(InitializeResponse::new(
            ProtocolVersion::V1,
        ))));

        assert_eq!(
            *heard.lock().unwrap_or_else(PoisonError::into_inner),
            vec![false, true],
            "one event before Left, Left last, and nothing after"
        );
    }

    /// The whole point of carrying the schema's union: one code path turns
    /// any variant into a method and a params object, with no arm per
    /// request kind anywhere in this client.
    #[test]
    fn any_request_becomes_a_method_and_its_params() {
        let request = ClientRequest::SetSessionModeRequest(SetSessionModeRequest::new(
            SessionId::new("s1"),
            "code".to_owned(),
        ));

        let untyped = untyped_request(&request).expect("a message this test wrote");

        assert_eq!(untyped.method(), "session/set_mode");
        assert_eq!(untyped.params()["sessionId"], "s1");
        assert_eq!(untyped.params()["modeId"], "code");
    }

    /// A notification serializes the same way.
    #[test]
    fn a_notification_becomes_a_method_and_its_params() {
        let notification =
            ClientNotification::CancelNotification(CancelNotification::new(SessionId::new("s1")));

        let untyped = untyped_notification(&notification).expect("a message this test wrote");

        assert_eq!(untyped.method(), "session/cancel");
        assert_eq!(untyped.params()["sessionId"], "s1");
    }

    /// An answer is read by the method it answers: an empty object answers
    /// `session/set_mode`, not whichever variant first accepts one.
    #[test]
    fn carried_an_answer_is_read_by_the_method_it_answers() {
        let Reply::Answered(answer) = reply("session/set_mode", Ok(serde_json::json!({}))) else {
            panic!("an empty object is a set_mode answer");
        };
        assert!(matches!(*answer, AgentResponse::SetSessionModeResponse(_)));

        let Reply::Answered(answer) = reply(
            "session/prompt",
            Ok(serde_json::json!({"stopReason": "end_turn"})),
        ) else {
            panic!("a prompt answer reads");
        };
        assert!(matches!(
            *answer,
            AgentResponse::PromptResponse(ref r) if r.stop_reason == StopReason::EndTurn
        ));
    }

    #[test]
    fn carried_an_answer_that_does_not_read_is_kept_as_it_arrived() {
        let Reply::Unnamed(raw) = reply("session/prompt", Ok(serde_json::json!({"nope": 1})))
        else {
            panic!("an unreadable answer must be kept");
        };
        assert_eq!(raw.method(), "session/prompt");
        assert_eq!(raw.body()["nope"], 1);
    }

    #[test]
    fn one_reply_an_error_from_the_agent_is_refused() {
        assert!(matches!(
            reply(
                "session/set_mode",
                Err(agent_client_protocol::Error::invalid_params())
            ),
            Reply::Refused(_)
        ));
    }

    /// A recording reply, and what it was called with.
    fn replied() -> (ReplyTo, Arc<Mutex<Vec<Reply>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        let reply_to: ReplyTo = Box::new(move |reply| {
            recording
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(reply);
        });
        (reply_to, seen)
    }

    fn a_request() -> ClientRequest {
        ClientRequest::SetSessionModeRequest(SetSessionModeRequest::new(
            SessionId::new("s1"),
            "code".to_owned(),
        ))
    }

    /// Once the agent has left, nothing it could answer is coming: a request
    /// made then is unanswered, not refused as though the agent were still
    /// starting.
    #[test]
    fn one_reply_a_request_after_left_is_unanswered() {
        let client = Client::new();
        client.left();

        let (reply_to, seen) = replied();
        client.request(a_request(), reply_to);

        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            matches!(seen[..], [Reply::Unanswered]),
            "a request after the agent left must be unanswered: {seen:?}"
        );
    }

    /// A request that read the connection just before the agent left, and
    /// enters the pending set just after `left` emptied it, must still get
    /// its one reply: nothing will ever take it out again.
    #[test]
    fn one_reply_a_request_entering_after_left_emptied_the_pending_set_is_unanswered() {
        let client = Client::new();
        client.left();

        let (reply_to, seen) = replied();
        let key = enter(&client.pending, reply_to);

        assert!(
            key.is_none(),
            "nothing will take a request out after `left`"
        );
        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            matches!(seen[..], [Reply::Unanswered]),
            "a request entered after `left` must be unanswered at once: {seen:?}"
        );
    }

    /// The agent leaving is reported once, however many ways the link
    /// learns of it.
    #[test]
    fn one_reply_the_agent_leaving_is_reported_once() {
        let client = Client::new();
        client.left();
        client.left();

        let seen = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        client.start(Arc::new(move |event| {
            recording
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(event);
        }));

        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(names(&seen), vec!["left"]);
    }

    /// Told no agent could be launched, the link says what it would have
    /// said had one started and left — `Left`, once.
    #[test]
    fn one_reply_a_link_told_the_agent_was_not_launched_reports_left_once() {
        let client = Client::new();
        client.not_launched();
        client.not_launched();

        let seen = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        client.start(Arc::new(move |event| {
            recording
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(event);
        }));

        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(names(&seen), vec!["left"]);
    }

    /// What the agent said never reaches a log through `Debug`.
    #[test]
    fn debug_names_the_shape_never_the_agents_words() {
        let secret = "the signed-in account is someone@example.com";
        let update = Event::Updated(Box::new(SessionNotification::new(
            SessionId::new("s1"),
            agent_client_protocol::schema::v1::SessionUpdate::AgentMessageChunk(
                agent_client_protocol::schema::v1::ContentChunk::new(
                    agent_client_protocol::schema::v1::ContentBlock::Text(
                        agent_client_protocol::schema::v1::TextContent::new(secret),
                    ),
                ),
            ),
        )));
        let answered = reply(
            "session/prompt",
            Ok(serde_json::json!({"stopReason": "end_turn", "_meta": {"note": secret}})),
        );

        for printed in [format!("{update:?}"), format!("{answered:?}")] {
            assert!(!printed.contains("someone@example.com"), "{printed}");
        }
    }

    /// `Unreachable`'s cause is a protocol error, and the library fills its
    /// `data` with whatever failed to parse. Neither `Display` (what
    /// `error = %e` logs) nor `Debug` may show it.
    #[test]
    fn an_unreachable_error_never_shows_the_agents_data() {
        let secret = "the signed-in account is someone@example.com";
        let error = Unreachable(agent_client_protocol::Error::internal_error().data(
            serde_json::json!({
                "account": secret,
            }),
        ));

        let displayed = error.to_string();
        let debugged = format!("{error:?}");
        assert!(!displayed.contains(secret), "{displayed}");
        assert!(!debugged.contains(secret), "{debugged}");
    }

    /// The name of each event, for comparing orders.
    fn names(events: &[Event]) -> Vec<&'static str> {
        events
            .iter()
            .map(|e| match e {
                Event::Ready(_) => "ready",
                Event::Updated(_) => "updated",
                Event::Asked(..) => "asked",
                Event::Unnamed(..) => "unnamed",
                Event::Left => "left",
            })
            .collect()
    }

    fn unnamed_event() -> Event {
        Event::Unnamed(None, Raw::new("x", serde_json::Value::Null))
    }

    /// `start` flushes what was buffered a round at a time, without holding
    /// the lock across an `emit` call. Buffer two events before `start`
    /// runs, then react to the first one flushed by reporting a third
    /// straight back into the same client. That third report must queue
    /// behind the second, not overtake it.
    #[test]
    fn in_order_a_report_made_while_flushing_does_not_overtake_what_was_already_buffered() {
        let client = Arc::new(Client::new());
        client.report(unnamed_event());
        client.report(Event::Left);

        let seen = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        let reentering = Arc::clone(&client);
        let emit: Emit<Event> = Arc::new(move |event| {
            let mut recorded = recording.lock().unwrap_or_else(PoisonError::into_inner);
            let first = recorded.is_empty();
            recorded.push(event);
            drop(recorded);
            if first {
                reentering.report(Event::Updated(Box::new(SessionNotification::new(
                    SessionId::new("s1"),
                    agent_client_protocol::schema::v1::SessionUpdate::AgentMessageChunk(
                        agent_client_protocol::schema::v1::ContentChunk::new(
                            agent_client_protocol::schema::v1::ContentBlock::Text(
                                agent_client_protocol::schema::v1::TextContent::new("x"),
                            ),
                        ),
                    ),
                ))));
            }
        });
        client.start(emit);

        let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(names(&seen), vec!["unnamed", "left", "updated"]);
    }
}
