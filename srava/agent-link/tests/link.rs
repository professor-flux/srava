//! Agent Link against a scripted agent, in one process, over the library's
//! own in-memory channel. No agent binary, no pipe, no clock.
//!
//! Each test is named for the guarantee it guards
//! (`agent-link/docs/design.md` §2); one that guards none says what it
//! pins.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::schema::v1::{
    AgentCapabilities, CancelNotification, ContentBlock, ContentChunk, InitializeRequest,
    InitializeResponse, PermissionOption, PermissionOptionKind, PromptCapabilities, PromptRequest,
    PromptResponse, RequestPermissionOutcome, SelectedPermissionOutcome, SetSessionModeRequest,
    SetSessionModeResponse, StopReason, TextContent, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol::{Agent, Channel, ConnectionTo, Dispatch, Responder, UntypedMessage};
use futures::StreamExt as _;
use futures::executor::LocalPool;
use futures::task::LocalSpawnExt as _;
use srava_agent_link::{
    AgentLink as _, AgentResponse, Client, ClientNotification, ClientRequest, Event, Reply,
    RequestPermissionRequest, RequestPermissionResponse, SessionId,
};

/// Everything a test saw, in the order it saw it.
#[derive(Clone)]
struct Recorder<T>(Arc<Mutex<Vec<T>>>);

impl<T: Clone> Recorder<T> {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }

    fn record(&self, item: T) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(item);
    }

    fn seen(&self) -> Vec<T> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// What the scripted agent does with a prompt.
#[derive(Clone, Copy)]
enum OnPrompt {
    /// Send a chunk, end the turn.
    Answer,
    /// Send a kind this build cannot name, then a chunk, then end.
    AnswerStrangely,
    /// Ask permission, wait for the answer, then end.
    AskFirst,
    /// Ask permission in a shape no permission request has, then end.
    AskUnreadably,
    /// Hold the turn open until cancelled.
    Stall,
    /// Ask the client for something it does not do, then end.
    AskForAFile,
}

#[derive(Default)]
struct Script {
    outcomes: Mutex<Vec<RequestPermissionOutcome>>,
    /// Answers to a request that was not a permission request's shape, as
    /// the text that came back.
    unreadable_answers: Mutex<Vec<String>>,
    refusals: Mutex<Vec<String>>,
    stalled: Mutex<Option<Responder<PromptResponse>>>,
    /// How many `session/cancel` notifications reached the agent.
    cancels: Mutex<usize>,
}

impl Script {
    fn outcomes(&self) -> Vec<RequestPermissionOutcome> {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn cancels(&self) -> usize {
        *self.cancels.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

type Cx = ConnectionTo<agent_client_protocol::Client>;

/// The one mode the scripted agent refuses.
const NO_SUCH_MODE: &str = "no-such-mode";

fn a_prompt() -> Vec<ContentBlock> {
    vec![ContentBlock::Text(TextContent::new("what is this"))]
}

fn a_cancel() -> ClientNotification {
    ClientNotification::CancelNotification(CancelNotification::new(SessionId::new("s1")))
}

fn chunk(session: &SessionId) -> agent_client_protocol::schema::v1::SessionNotification {
    agent_client_protocol::schema::v1::SessionNotification::new(
        session.clone(),
        agent_client_protocol::schema::v1::SessionUpdate::AgentMessageChunk(ContentChunk::new(
            ContentBlock::Text(TextContent::new("here is what I found")),
        )),
    )
}

fn permission(session: SessionId) -> RequestPermissionRequest {
    RequestPermissionRequest::new(
        session,
        ToolCallUpdate::new("a tool call", ToolCallUpdateFields::new()),
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
        ],
    )
}

fn allow() -> RequestPermissionResponse {
    RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
        SelectedPermissionOutcome::new("allow"),
    ))
}

/// An agent that does what `on_prompt` says and records what it saw.
#[expect(
    clippy::too_many_lines,
    reason = "one scripted agent with its prompt behaviours, read top to bottom"
)]
async fn scripted_agent(side: Channel, script: Arc<Script>, on_prompt: OnPrompt) {
    let on_a_prompt = Arc::clone(&script);
    let on_cancel = Arc::clone(&script);
    let result = Agent
        .builder()
        .name("scripted")
        .on_receive_request(
            async move |init: InitializeRequest,
                        responder: Responder<InitializeResponse>,
                        _: Cx| {
                responder.respond(
                    InitializeResponse::new(init.protocol_version).agent_capabilities(
                        AgentCapabilities::new()
                            .prompt_capabilities(PromptCapabilities::new().image(true)),
                    ),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |prompt: PromptRequest, responder: Responder<PromptResponse>, cx: Cx| {
                let session = prompt.session_id.clone();
                match on_prompt {
                    OnPrompt::Answer => {
                        cx.send_notification(chunk(&session))?;
                        responder.respond(PromptResponse::new(StopReason::EndTurn))
                    }
                    OnPrompt::AnswerStrangely => {
                        cx.send_notification(UntypedMessage::new(
                            "session/update",
                            serde_json::json!({
                                "sessionId": "s1",
                                "sessionUpdate": "something_this_build_has_never_heard_of",
                                "payload": 42,
                            }),
                        )?)?;
                        cx.send_notification(chunk(&session))?;
                        responder.respond(PromptResponse::new(StopReason::EndTurn))
                    }
                    OnPrompt::AskFirst => {
                        let script = Arc::clone(&on_a_prompt);
                        let asking = cx.clone();
                        cx.spawn(async move {
                            let answer = asking
                                .send_request(permission(session))
                                .block_task()
                                .await?;
                            script
                                .outcomes
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(answer.outcome);
                            responder.respond(PromptResponse::new(StopReason::EndTurn))
                        })
                    }
                    OnPrompt::AskUnreadably => {
                        let script = Arc::clone(&on_a_prompt);
                        let asking = cx.clone();
                        cx.spawn(async move {
                            let answer = asking
                                .send_request(
                                    UntypedMessage::new(
                                        "session/request_permission",
                                        serde_json::json!({"sessionId": "s1", "nonsense": true}),
                                    )
                                    .expect("a json object"),
                                )
                                .block_task()
                                .await?;
                            script
                                .unreadable_answers
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(answer.to_string());
                            responder.respond(PromptResponse::new(StopReason::EndTurn))
                        })
                    }
                    OnPrompt::Stall => {
                        *on_a_prompt
                            .stalled
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner) = Some(responder);
                        Ok(())
                    }
                    OnPrompt::AskForAFile => {
                        let script = Arc::clone(&on_a_prompt);
                        let asking = cx.clone();
                        cx.spawn(async move {
                            let refused = asking
                                .send_request(
                                    UntypedMessage::new(
                                        "fs/read_text_file",
                                        serde_json::json!({"sessionId": "s1", "path": "/x"}),
                                    )
                                    .expect("a json object"),
                                )
                                .block_task()
                                .await;
                            script
                                .refusals
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(
                                    refused
                                        .expect_err("the client does not read files")
                                        .to_string(),
                                );
                            responder.respond(PromptResponse::new(StopReason::EndTurn))
                        })
                    }
                }
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |set: SetSessionModeRequest,
                        responder: Responder<SetSessionModeResponse>,
                        _: Cx| {
                if set.mode_id.0.as_ref() == NO_SUCH_MODE {
                    responder.respond_with_error(agent_client_protocol::Error::invalid_params())
                } else {
                    responder.respond(SetSessionModeResponse::new())
                }
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_: CancelNotification, _: Cx| {
                *on_cancel
                    .cancels
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) += 1;
                if let Some(responder) = on_cancel
                    .stalled
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                {
                    responder.respond(PromptResponse::new(StopReason::Cancelled))?;
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_to(side)
        .await;
    if let Err(error) = result {
        eprintln!("scripted agent ended with {error}");
    }
}

/// An agent that answers `session/prompt` with a body no `PromptResponse`
/// can parse. Untyped, because a typed responder can only send what parses.
async fn an_agent_whose_answer_does_not_parse(side: Channel, _script: Arc<Script>) {
    let result = Agent
        .builder()
        .name("nonsense")
        .on_receive_dispatch(
            async move |dispatch: Dispatch, _cx: Cx| {
                let Dispatch::Request(message, responder) = dispatch else {
                    return Ok(());
                };
                let answer = match message.method() {
                    "initialize" => {
                        serde_json::to_value(InitializeResponse::new(ProtocolVersion::V1))?
                    }
                    _ => serde_json::json!({
                        "thisIsNotAStopReason": "but it is what the agent actually sent"
                    }),
                };
                responder.respond(answer)?;
                Ok(())
            },
            agent_client_protocol::on_receive_dispatch!(),
        )
        .connect_to(side)
        .await;
    if let Err(error) = result {
        eprintln!("the nonsense agent ended with {error}");
    }
}

/// An event reported, or a reply to a request, in the one order both
/// arrived in.
#[derive(Debug, Clone)]
enum Heard {
    Event(Event),
    Reply(Reply),
}

/// The link and the agent each on an executor of their own, so that one can
/// be dropped while the other keeps running.
struct World {
    link: Arc<Client>,
    script: Arc<Script>,
    heard: Recorder<Heard>,
    link_pool: LocalPool,
    agent_pool: LocalPool,
    /// Set when `run` has returned.
    returned: Arc<AtomicBool>,
}

impl World {
    fn new(on_prompt: OnPrompt) -> Self {
        Self::against(move |side, script| scripted_agent(side, script, on_prompt))
    }

    fn against<F: Future<Output = ()> + 'static>(
        agent: impl FnOnce(Channel, Arc<Script>) -> F,
    ) -> Self {
        let mut world = Self::unstarted(agent);
        let handle = world.heard.clone();
        world
            .link
            .start(Arc::new(move |event| handle.record(Heard::Event(event))));
        world.settle();
        world
    }

    /// Running, with nothing yet listening.
    fn unstarted<F: Future<Output = ()> + 'static>(
        agent: impl FnOnce(Channel, Arc<Script>) -> F,
    ) -> Self {
        let (link_side, agent_side) = Channel::duplex();
        let link = Arc::new(Client::new());
        let script = Arc::new(Script::default());

        let agent_pool = LocalPool::new();
        agent_pool
            .spawner()
            .spawn_local(agent(agent_side, Arc::clone(&script)))
            .expect("the agent task spawns");

        let link_pool = LocalPool::new();
        let running = Arc::clone(&link);
        let returned = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&returned);
        link_pool
            .spawner()
            .spawn_local(async move {
                if let Err(error) = running.run(link_side).await {
                    eprintln!("the link ended with {error}");
                }
                done.store(true, Ordering::SeqCst);
            })
            .expect("the link task spawns");

        Self {
            link,
            script,
            heard: Recorder::new(),
            link_pool,
            agent_pool,
            returned,
        }
    }

    /// Runs both sides until neither has anything left to do.
    fn settle(&mut self) {
        for _ in 0..16 {
            self.link_pool.run_until_stalled();
            self.agent_pool.run_until_stalled();
        }
    }

    /// Reports made from a thread of their own arrive when they arrive.
    fn wait_for(&mut self, what: impl Fn(&[Heard]) -> bool) {
        let began = Instant::now();
        while !what(&self.heard.seen()) {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "waited too long; heard {:?}",
                self.heard.seen()
            );
            self.settle();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Sends `request`, its reply recorded beside everything else heard.
    fn request(&mut self, request: ClientRequest) {
        let handle = self.heard.clone();
        self.link.request(
            request,
            Box::new(move |reply| handle.record(Heard::Reply(reply))),
        );
        self.settle();
    }

    fn prompt(&mut self) {
        self.request(ClientRequest::PromptRequest(PromptRequest::new(
            SessionId::new("s1"),
            a_prompt(),
        )));
    }

    /// Everything heard after `Ready`.
    fn since_ready(&self) -> Vec<Heard> {
        let heard = self.heard.seen();
        let ready = heard
            .iter()
            .position(|h| matches!(h, Heard::Event(Event::Ready(_))))
            .expect("the agent answered initialize");
        heard[ready + 1..].to_vec()
    }

    fn replies(&self) -> Vec<Reply> {
        self.heard
            .seen()
            .into_iter()
            .filter_map(|h| match h {
                Heard::Reply(reply) => Some(reply),
                Heard::Event(_) => None,
            })
            .collect()
    }
}

/// What was heard, as short names, in order.
fn order(heard: &[Heard]) -> Vec<&'static str> {
    heard
        .iter()
        .map(|h| match h {
            Heard::Event(Event::Ready(_)) => "ready",
            Heard::Event(Event::Updated(_)) => "updated",
            Heard::Event(Event::Asked(..)) => "asked",
            Heard::Event(Event::Unnamed(..)) => "unnamed",
            Heard::Event(Event::Left) => "left",
            Heard::Reply(Reply::Answered(_)) => "answered",
            Heard::Reply(Reply::Refused(_)) => "refused",
            Heard::Reply(Reply::Unnamed(_)) => "reply_unnamed",
            Heard::Reply(Reply::Unanswered) => "unanswered",
        })
        .collect()
}

#[test]
fn carried_ready_carries_what_the_agent_answered_to_initialize() {
    let w = World::new(OnPrompt::Answer);

    let heard = w.heard.seen();
    let [Heard::Event(Event::Ready(initialised))] = &heard[..] else {
        panic!("the first and only thing heard is Ready: {heard:?}");
    };
    assert!(initialised.agent_capabilities.prompt_capabilities.image);
}

#[test]
fn carried_a_kind_the_schema_cannot_name_arrives_unnamed_and_the_rest_still_arrives() {
    let mut w = World::new(OnPrompt::AnswerStrangely);
    w.prompt();

    let heard = w.since_ready();
    assert_eq!(order(&heard), vec!["unnamed", "updated", "answered"]);
    let Heard::Event(Event::Unnamed(session, raw)) = &heard[0] else {
        unreachable!("checked above");
    };
    assert_eq!(*session, Some(SessionId::new("s1")));
    assert_eq!(raw.method(), "session/update");
    assert!(
        raw.body()
            .to_string()
            .contains("something_this_build_has_never_heard_of")
    );
}

#[test]
fn carried_an_answer_that_does_not_parse_is_unnamed() {
    let mut w = World::against(an_agent_whose_answer_does_not_parse);
    w.prompt();

    let replies = w.replies();
    let [Reply::Unnamed(raw)] = &replies[..] else {
        panic!("the answer was not kept as what arrived: {replies:?}");
    };
    assert_eq!(raw.method(), "session/prompt");
    assert!(
        raw.body()
            .to_string()
            .contains("but it is what the agent actually sent")
    );
}

#[test]
fn carried_a_request_srava_does_not_support_is_answered_and_reported_unnamed() {
    let mut w = World::new(OnPrompt::AskForAFile);
    w.prompt();

    assert_eq!(
        w.script
            .refusals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        1,
        "the agent was answered"
    );
    let heard = w.since_ready();
    assert!(
        heard.iter().any(|h| matches!(
            h,
            Heard::Event(Event::Unnamed(Some(s), raw))
                if *s == SessionId::new("s1") && raw.method() == "fs/read_text_file"
        )),
        "the request was not reported: {heard:?}"
    );
    assert_eq!(order(&heard).last(), Some(&"answered"));
}

#[test]
fn consent_a_permission_request_is_asked_and_the_answer_goes_back_under_its_id() {
    let mut w = World::new(OnPrompt::AskFirst);
    w.prompt();

    let asked: Vec<_> = w
        .since_ready()
        .into_iter()
        .filter_map(|h| match h {
            Heard::Event(Event::Asked(id, _)) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1);
    assert!(w.script.outcomes().is_empty(), "nobody has answered yet");
    assert!(w.replies().is_empty(), "the agent is waiting on the answer");

    w.link.answer(asked[0].clone(), allow());
    w.settle();
    assert_eq!(w.script.outcomes(), vec![allow().outcome]);
    assert!(matches!(w.replies()[..], [Reply::Answered(_)]));
}

#[test]
fn consent_an_unreadable_permission_request_is_answered_cancelled_and_reported() {
    let mut w = World::new(OnPrompt::AskUnreadably);
    w.prompt();

    let answers = w
        .script
        .unreadable_answers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(answers.len(), 1, "the request was left hanging");
    assert!(answers[0].contains("cancelled"), "{answers:?}");
    let heard = w.since_ready();
    assert!(
        heard.iter().any(|h| matches!(
            h,
            Heard::Event(Event::Unnamed(Some(_), raw)) if raw.method() == "session/request_permission"
        )),
        "the request was not reported: {heard:?}"
    );
    assert!(
        !heard
            .iter()
            .any(|h| matches!(h, Heard::Event(Event::Asked(..)))),
        "an unreadable request was put to a person: {heard:?}"
    );
}

#[test]
fn consent_a_second_answer_for_the_same_request_is_ignored() {
    let mut w = World::new(OnPrompt::AskFirst);
    w.prompt();

    let id = w
        .since_ready()
        .into_iter()
        .find_map(|h| match h {
            Heard::Event(Event::Asked(id, _)) => Some(id),
            _ => None,
        })
        .expect("the agent asked");
    w.link.answer(id.clone(), allow());
    w.settle();
    w.link.answer(
        id,
        RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
    );
    w.settle();

    assert_eq!(w.script.outcomes(), vec![allow().outcome]);
}

/// A question still asked when the agent leaves has nobody to receive its
/// answer: the link lets it go rather than hold it, and an `answer` given
/// afterwards sends nothing and reports nothing.
#[test]
fn consent_a_question_still_asked_when_the_agent_leaves_gets_no_answer() {
    let mut w = World::new(OnPrompt::AskFirst);
    w.prompt();
    let id = w
        .since_ready()
        .into_iter()
        .find_map(|h| match h {
            Heard::Event(Event::Asked(id, _)) => Some(id),
            _ => None,
        })
        .expect("the agent asked");
    let held = format!("{:?}", w.link);
    assert!(held.contains("asked: 1"), "the question is held: {held}");

    let agent = std::mem::replace(&mut w.agent_pool, LocalPool::new());
    drop(agent);
    w.wait_for(|heard| heard.iter().any(|h| matches!(h, Heard::Event(Event::Left))));
    w.settle();

    let held = format!("{:?}", w.link);
    assert!(
        held.contains("asked: 0"),
        "a question the agent left behind is still held for an answer: {held}"
    );
    w.link.answer(id, allow());
    w.settle();
    assert!(w.script.outcomes().is_empty());
    assert_eq!(order(&w.heard.seen()).last(), Some(&"left"));
}

#[test]
fn in_order_what_the_agent_said_arrives_before_the_answer_that_ends_it() {
    let mut w = World::new(OnPrompt::Answer);
    w.prompt();

    assert_eq!(order(&w.since_ready()), vec!["updated", "answered"]);
}

#[test]
fn in_order_reports_made_before_start_are_delivered_when_it_runs() {
    let mut w = World::unstarted(|side, script| scripted_agent(side, script, OnPrompt::Answer));
    w.settle();
    assert!(w.heard.seen().is_empty());

    let handle = w.heard.clone();
    w.link
        .start(Arc::new(move |event| handle.record(Heard::Event(event))));
    assert_eq!(order(&w.heard.seen()), vec!["ready"]);

    w.prompt();
    assert_eq!(order(&w.since_ready()), vec!["updated", "answered"]);
}

#[test]
fn one_reply_a_request_before_ready_is_refused() {
    let link = Client::new();
    let heard = Recorder::new();
    let handle = heard.clone();
    link.request(
        ClientRequest::PromptRequest(PromptRequest::new(SessionId::new("s1"), a_prompt())),
        Box::new(move |reply| handle.record(reply)),
    );

    assert!(matches!(heard.seen()[..], [Reply::Refused(_)]));
}

#[test]
fn one_reply_an_error_from_the_agent_is_refused() {
    let mut w = World::new(OnPrompt::Answer);
    w.request(ClientRequest::SetSessionModeRequest(
        SetSessionModeRequest::new(SessionId::new("s1"), NO_SUCH_MODE.to_owned()),
    ));

    assert!(matches!(w.replies()[..], [Reply::Refused(_)]));
}

#[test]
fn one_reply_a_request_in_flight_when_the_agent_leaves_is_unanswered_before_left() {
    let mut w = World::new(OnPrompt::Stall);
    w.prompt();
    assert!(w.replies().is_empty(), "the agent is holding the turn");

    // Dropping the agent's executor drops its side of the channel.
    let agent = std::mem::replace(&mut w.agent_pool, LocalPool::new());
    drop(agent);
    w.wait_for(|heard| heard.iter().any(|h| matches!(h, Heard::Event(Event::Left))));
    w.settle();

    assert_eq!(order(&w.since_ready()), vec!["unanswered", "left"]);
}

#[test]
fn one_reply_a_stopped_client_reports_left_once_and_answers_what_was_waiting() {
    let mut w = World::new(OnPrompt::Stall);
    w.prompt();
    assert!(w.replies().is_empty(), "the agent is holding the turn");

    w.link.stop();
    w.link.stop();
    w.settle();

    assert_eq!(order(&w.since_ready()), vec!["unanswered", "left"]);
    assert!(
        w.returned.load(Ordering::SeqCst),
        "`run` returns once stopped"
    );
}

#[test]
fn one_reply_a_client_stopped_before_it_runs_returns_from_run_at_once_with_left() {
    let link = Arc::new(Client::new());
    let heard = Recorder::new();
    let handle = heard.clone();
    link.start(Arc::new(move |event| handle.record(Heard::Event(event))));
    link.stop();

    // The agent side of the channel is never served: `run` must not wait
    // for it. It runs on a thread of its own, so a `run` that does wait
    // fails this test at the timeout instead of hanging it.
    let (done, returned) = std::sync::mpsc::channel();
    let running = Arc::clone(&link);
    std::thread::spawn(move || {
        let (link_side, _agent_side) = Channel::duplex();
        let mut pool = LocalPool::new();
        let result = pool.run_until(running.run(link_side));
        let _ = done.send(result.is_ok());
    });
    let ok = returned
        .recv_timeout(Duration::from_secs(10))
        .expect("`run` waited for an agent that was never served");

    assert!(ok);
    assert_eq!(order(&heard.seen()), vec!["left"]);
}

#[test]
fn a_cancel_reaches_the_agent_and_the_turn_is_answered() {
    let mut w = World::new(OnPrompt::Stall);
    w.prompt();
    w.link.notify(ClientNotification::CancelNotification(
        CancelNotification::new(SessionId::new("s1")),
    ));
    w.settle();

    let replies = w.replies();
    let [Reply::Answered(answer)] = &replies[..] else {
        panic!("the turn was not answered: {replies:?}");
    };
    assert!(matches!(
        **answer,
        AgentResponse::PromptResponse(PromptResponse {
            stop_reason: StopReason::Cancelled,
            ..
        })
    ));
}

/// A notification with no connection open is dropped, never held and sent
/// once one opens: a cancel sent late would end a turn begun after it.
/// Nothing reports it, so `Left` stays the last event.
#[test]
fn a_notification_with_no_connection_is_dropped_not_sent_later() {
    let mut w = World::unstarted(|side, script| scripted_agent(side, script, OnPrompt::Answer));
    // `run` has not been polled yet: the link is not Ready.
    w.link.notify(a_cancel());
    w.settle();
    let handle = w.heard.clone();
    w.link
        .start(Arc::new(move |event| handle.record(Heard::Event(event))));
    assert_eq!(order(&w.heard.seen()), vec!["ready"]);
    assert_eq!(
        w.script.cancels(),
        0,
        "a notification made before Ready reached the agent"
    );

    w.link.notify(a_cancel());
    w.settle();
    assert_eq!(
        w.script.cancels(),
        1,
        "a notification after Ready must arrive"
    );

    let agent = std::mem::replace(&mut w.agent_pool, LocalPool::new());
    drop(agent);
    w.wait_for(|heard| heard.iter().any(|h| matches!(h, Heard::Event(Event::Left))));
    w.link.notify(a_cancel());
    w.settle();
    assert_eq!(order(&w.heard.seen()).last(), Some(&"left"));
}

/// Carries frames between the link and the agent until it is cut. Cut, it
/// stops reading what the link writes and drops that reader, but keeps
/// every other end open — so the link's writer fails while its reader never
/// sees the stream end.
fn relay(
    link_facing: Channel,
    agent_facing: Channel,
    cut: Arc<AtomicBool>,
) -> (impl Future<Output = ()>, impl Future<Output = ()>) {
    let Channel {
        rx: mut from_link,
        tx: to_link,
    } = link_facing;
    let Channel {
        rx: mut from_agent,
        tx: to_agent,
    } = agent_facing;
    let up = async move {
        while let Some(frame) = from_link.next().await {
            if cut.load(Ordering::SeqCst) || to_agent.unbounded_send(frame).is_err() {
                break;
            }
        }
        drop(from_link);
        let _kept_open = to_agent;
        std::future::pending::<()>().await;
    };
    let down = async move {
        while let Some(frame) = from_agent.next().await {
            if to_link.unbounded_send(frame).is_err() {
                break;
            }
        }
        let _kept_open = to_link;
        std::future::pending::<()>().await;
    };
    (up, down)
}

/// The link ending through a broken writer rather than the agent closing
/// the stream: every request still gets its one reply, and `Left` is still
/// reported, last.
#[test]
fn one_reply_a_link_whose_writing_breaks_still_replies_and_leaves() {
    let cut = Arc::new(AtomicBool::new(false));
    let relaying = Arc::clone(&cut);
    // `World` hands over the end facing the link; the scripted agent gets a
    // channel of its own, with the relay between the two.
    let mut w = World::against(move |link_facing, script| {
        let (agent_facing, scripted_side) = Channel::duplex();
        let (up, down) = relay(link_facing, agent_facing, relaying);
        async move {
            futures::join!(
                up,
                down,
                scripted_agent(scripted_side, script, OnPrompt::Stall)
            );
        }
    });
    w.prompt();
    assert!(w.replies().is_empty(), "the agent is holding the turn");

    cut.store(true, Ordering::SeqCst);
    // The first write after the cut is taken and lost; the next finds the
    // reader gone.
    w.prompt();
    w.prompt();
    w.wait_for(|heard| heard.iter().any(|h| matches!(h, Heard::Event(Event::Left))));
    w.settle();

    assert_eq!(
        order(&w.since_ready()),
        vec!["unanswered", "unanswered", "unanswered", "left"]
    );
}

/// A command line that parses but names no program on any machine.
const NO_SUCH_AGENT: &str = "/nonexistent/srava-test-no-such-agent";

/// An agent that cannot be spawned never answers `initialize`, so it is
/// never `Ready`; `Left` must still be reported, so whoever waits on the
/// agent hears that nothing more will come.
#[test]
fn one_reply_an_agent_that_cannot_be_spawned_is_left() {
    let link = Arc::new(Client::new());
    let heard = Recorder::new();
    let handle = heard.clone();
    link.start(Arc::new(move |event| handle.record(Heard::Event(event))));

    let adapter = srava_agent_link::agent(NO_SUCH_AGENT).expect("a command line that parses");
    let ran = futures::executor::block_on(Arc::clone(&link).run(adapter));

    assert!(
        ran.is_err(),
        "an agent that cannot be spawned is unreachable"
    );
    assert_eq!(order(&heard.seen()), vec!["left"]);

    let replied = heard.clone();
    link.request(
        ClientRequest::PromptRequest(PromptRequest::new(SessionId::new("s1"), a_prompt())),
        Box::new(move |reply| replied.record(Heard::Reply(reply))),
    );
    assert_eq!(order(&heard.seen()), vec!["left", "unanswered"]);
}

/// Guards none: pins that `Unreachable` carries its cause as a source,
/// not only in its message, so whoever logs it with `error = %e` can
/// still walk to the cause with `error.source()`.
#[test]
fn unreachable_carries_its_cause_as_a_source() {
    let link = Arc::new(Client::new());
    link.start(Arc::new(|_event| {}));

    let adapter = srava_agent_link::agent(NO_SUCH_AGENT).expect("a command line that parses");
    let ran = futures::executor::block_on(Arc::clone(&link).run(adapter));

    let error = ran.expect_err("an agent that cannot be spawned is unreachable");
    assert!(
        std::error::Error::source(&error).is_some(),
        "Unreachable must carry its cause as a source"
    );
}

/// The agent's process dying the instant the connection opens, before it
/// ever answers `initialize`, races the closed connection against the
/// failed `initialize` inside `run`: whichever the link learns of first,
/// `Ready` was never reported, so this must still be `Unreachable`, not a
/// quiet `Ok(())`.
#[test]
fn one_reply_the_agent_dying_before_it_answers_initialize_is_unreachable() {
    let (link_side, agent_side) = Channel::duplex();
    drop(agent_side);

    let link = Arc::new(Client::new());
    let heard = Recorder::new();
    let handle = heard.clone();
    link.start(Arc::new(move |event| handle.record(Heard::Event(event))));

    let ran = futures::executor::block_on(Arc::clone(&link).run(link_side));

    assert!(
        ran.is_err(),
        "an agent that died before answering initialize is unreachable"
    );
    assert_eq!(order(&heard.seen()), vec!["left"]);
}
