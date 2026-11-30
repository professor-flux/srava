//! Turn View against Agent Link: the order its effects reach the world in,
//! against substitutes of the link, and a whole turn against the real link
//! and a scripted agent over the library's in-memory channel. Every other
//! rule is tested on `step` and `showing`.

use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::schema::v1::{
    AgentCapabilities, CancelNotification, ContentBlock, ContentChunk, InitializeRequest,
    InitializeResponse, PermissionOption, PermissionOptionKind, PromptRequest, PromptResponse,
    RequestPermissionOutcome, RequestPermissionRequest, SelectedPermissionOutcome,
    SessionNotification, SessionUpdate, StopReason, TextContent, ToolCallUpdate,
    ToolCallUpdateFields,
};
use agent_client_protocol::{Agent, Channel, ConnectionTo, Responder};
use futures::executor::LocalPool;
use futures::task::LocalSpawnExt as _;
use srava_agent_link::{
    AgentLink, Client, ClientNotification, ClientRequest, Emit, Event, Reply, ReplyTo, RequestId,
    RequestPermissionResponse,
};
use srava_turn_view::{
    Action, ErrorCode, Failure, PermissionOptionId, Question, QuestionScreen, SessionId, Turn,
    TurnScreen, TurnState, TurnView, Turns as _,
};

/// A list that only grows, shared with whatever records into it.
struct Seen<T>(Arc<Mutex<Vec<T>>>);

impl<T: Clone> Seen<T> {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }
    fn record(&self, item: T) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(item);
    }
    fn all(&self) -> Vec<T> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl<T> Clone for Seen<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

type OnTurns = Box<dyn Fn(&[Turn]) + Send + Sync>;
type OnQuestions = Box<dyn Fn(&[Question], &Emit<Action>) + Send + Sync>;

/// Both screens: every list of turns shown, and something to do on each
/// list of turns or of questions.
struct Screen {
    lists: Seen<Vec<Turn>>,
    emit: Mutex<Option<Emit<Action>>>,
    on_turns: Mutex<Option<OnTurns>>,
    on_questions: Mutex<Option<OnQuestions>>,
}

impl Screen {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            lists: Seen::new(),
            emit: Mutex::new(None),
            on_turns: Mutex::new(None),
            on_questions: Mutex::new(None),
        })
    }

    fn on_turns(&self, hook: impl Fn(&[Turn]) + Send + Sync + 'static) {
        *self.on_turns.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hook));
    }

    fn on_questions(&self, hook: impl Fn(&[Question], &Emit<Action>) + Send + Sync + 'static) {
        *self
            .on_questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hook));
    }

    /// The states the first turn in each list shown went through, each once.
    fn states(&self) -> Vec<TurnState> {
        let mut states: Vec<TurnState> = Vec::new();
        for list in self.lists.all() {
            if let Some(turn) = list.first()
                && states.last() != Some(&turn.state)
            {
                states.push(turn.state.clone());
            }
        }
        states
    }
}

impl TurnScreen for Screen {
    fn show(&self, turns: Vec<Turn>) {
        self.lists.record(turns.clone());
        if let Some(hook) = self
            .on_turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            hook(&turns);
        }
    }
}

impl QuestionScreen for Screen {
    fn start(&self, emit: Emit<Action>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }
    fn show(&self, questions: Vec<Question>) {
        let emit = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let (Some(hook), Some(emit)) = (
            self.on_questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref(),
            emit,
        ) {
            hook(&questions, &emit);
        }
    }
}

/// A link that writes down what it was asked to send, and answers a
/// request inside `request` when told to.
struct Link {
    sent: Seen<String>,
    refuse_at_once: bool,
}

impl AgentLink for Link {
    fn start(&self, _: Emit<Event>) {}
    fn request(&self, request: ClientRequest, reply: ReplyTo) {
        self.sent.record(request.method().to_owned());
        if self.refuse_at_once {
            reply(Reply::Refused(srava_agent_link::link::Error::new(
                -32000,
                "the agent is not ready",
            )));
        }
    }
    fn notify(&self, notification: ClientNotification) {
        self.sent.record(notification.method().to_owned());
    }
    fn answer(&self, _: RequestId, _: RequestPermissionResponse) {}
}

fn s1() -> SessionId {
    SessionId::new("s1")
}

fn words(text: &str) -> Vec<ContentBlock> {
    vec![ContentBlock::from(text)]
}

#[test]
fn one_turn_a_reply_that_arrives_inside_the_send_is_shown_after_the_send() {
    let screen = Screen::new();
    let link = Arc::new(Link {
        sent: Seen::new(),
        refuse_at_once: true,
    });
    let turns = TurnView::new(
        link,
        Arc::clone(&screen) as Arc<dyn TurnScreen>,
        Arc::clone(&screen) as Arc<dyn QuestionScreen>,
    );

    turns.prompt(s1(), words("what is this"));

    assert_eq!(
        screen.states(),
        vec![
            TurnState::Running,
            TurnState::Failed(Failure::Refused {
                code: ErrorCode::from(-32000),
                message: "the agent is not ready".to_owned(),
            })
        ],
        "the turn's end was shown before its start"
    );
}

#[test]
fn one_turn_a_prompt_from_inside_show_is_sent_after_what_caused_the_show() {
    let screen = Screen::new();
    let sent = Seen::new();
    let link = Arc::new(Link {
        sent: sent.clone(),
        refuse_at_once: false,
    });
    let turns = TurnView::new(
        link,
        Arc::clone(&screen) as Arc<dyn TurnScreen>,
        Arc::clone(&screen) as Arc<dyn QuestionScreen>,
    );
    let again = Arc::downgrade(&turns);
    let asked_again = Arc::new(Mutex::new(false));
    screen.on_turns(move |turns| {
        let mut asked = asked_again.lock().unwrap_or_else(PoisonError::into_inner);
        if !*asked && turns.iter().any(|turn| turn.state == TurnState::Running) {
            *asked = true;
            drop(asked);
            if let Some(turns) = again.upgrade() {
                turns.prompt(s1(), words("and this"));
            }
        }
    });

    turns.prompt(s1(), words("what is this"));

    assert_eq!(sent.all(), vec!["session/prompt", "session/cancel"]);
}

#[test]
fn a_step_that_changes_no_turn_does_not_show_the_turns_again() {
    let screen = Screen::new();
    let link = Arc::new(Link {
        sent: Seen::new(),
        refuse_at_once: false,
    });
    let turns = TurnView::new(
        link,
        Arc::clone(&screen) as Arc<dyn TurnScreen>,
        Arc::clone(&screen) as Arc<dyn QuestionScreen>,
    );
    turns.prompt(s1(), words("what is this"));
    let before = screen.lists.all().len();

    turns.heard(Event::Updated(Box::new(SessionNotification::new(
        SessionId::new("idle"),
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("stray"))),
    ))));
    let emit = screen
        .emit
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("started");
    emit(Action::Dismiss(RequestId::Number(9)));
    turns.heard(Event::Ready(Box::new(InitializeResponse::new(
        ProtocolVersion::V1,
    ))));

    assert_eq!(
        screen.lists.all().len(),
        before,
        "shown again with nothing changed"
    );

    turns.heard(Event::Updated(Box::new(SessionNotification::new(
        s1(),
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("hi"))),
    ))));
    assert_eq!(
        screen.lists.all().len(),
        before + 1,
        "a change was not shown"
    );
}

type Cx = ConnectionTo<agent_client_protocol::Client>;

/// What the scripted agent does with a prompt.
#[derive(Clone, Copy)]
enum OnPrompt {
    /// Say something, then end the turn.
    Answer,
    /// Ask permission, and end the turn once answered.
    AskFirst,
    /// Hold the turn open until cancelled.
    Stall,
}

#[derive(Default)]
struct Script {
    /// What the agent saw, in order: a method, or a prompt's first words.
    saw: Mutex<Vec<String>>,
    outcomes: Mutex<Vec<RequestPermissionOutcome>>,
    stalled: Mutex<Option<Responder<PromptResponse>>>,
}

impl Script {
    fn saw(&self, what: String) {
        self.saw
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(what);
    }
}

fn first_words(prompt: &PromptRequest) -> String {
    match prompt.prompt.first() {
        Some(ContentBlock::Text(text)) => text.text.clone(),
        _ => String::new(),
    }
}

async fn scripted_agent(side: Channel, script: Arc<Script>, on_prompt: OnPrompt) {
    let (on_a_prompt, on_cancel) = (Arc::clone(&script), script);
    let result = Agent
        .builder()
        .name("scripted")
        .on_receive_request(
            async move |init: InitializeRequest,
                        responder: Responder<InitializeResponse>,
                        _: Cx| {
                responder.respond(
                    InitializeResponse::new(init.protocol_version)
                        .agent_capabilities(AgentCapabilities::new()),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |prompt: PromptRequest, responder: Responder<PromptResponse>, cx: Cx| {
                on_a_prompt.saw(first_words(&prompt));
                let session = prompt.session_id.clone();
                match on_prompt {
                    OnPrompt::Answer => {
                        cx.send_notification(SessionNotification::new(
                            session,
                            SessionUpdate::AgentMessageChunk(ContentChunk::new(
                                ContentBlock::Text(TextContent::new("here is what I found")),
                            )),
                        ))?;
                        responder.respond(PromptResponse::new(StopReason::EndTurn))
                    }
                    OnPrompt::AskFirst => {
                        let script = Arc::clone(&on_a_prompt);
                        let asking = cx.clone();
                        cx.spawn(async move {
                            let ask = RequestPermissionRequest::new(
                                session,
                                ToolCallUpdate::new("tc", ToolCallUpdateFields::new()),
                                vec![
                                    PermissionOption::new(
                                        "allow",
                                        "Allow",
                                        PermissionOptionKind::AllowOnce,
                                    ),
                                    PermissionOption::new(
                                        "reject",
                                        "Reject",
                                        PermissionOptionKind::RejectOnce,
                                    ),
                                ],
                            );
                            let answer = asking.send_request(ask).block_task().await?;
                            script
                                .outcomes
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(answer.outcome);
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
                }
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_: CancelNotification, _: Cx| {
                on_cancel.saw("session/cancel".to_owned());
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

struct World {
    turns: Arc<TurnView>,
    screen: Arc<Screen>,
    script: Arc<Script>,
    client_pool: LocalPool,
    agent_pool: LocalPool,
}

impl World {
    fn new(on_prompt: OnPrompt) -> Self {
        let (client_side, agent_side) = Channel::duplex();
        let link = Arc::new(Client::new());
        let screen = Screen::new();
        let turns = TurnView::new(
            Arc::clone(&link) as Arc<dyn AgentLink>,
            Arc::clone(&screen) as Arc<dyn TurnScreen>,
            Arc::clone(&screen) as Arc<dyn QuestionScreen>,
        );
        let hearing = Arc::downgrade(&turns);
        link.start(Arc::new(move |event| {
            if let Some(turns) = hearing.upgrade() {
                turns.heard(event);
            }
        }));
        let script = Arc::new(Script::default());

        let agent_pool = LocalPool::new();
        agent_pool
            .spawner()
            .spawn_local(scripted_agent(agent_side, Arc::clone(&script), on_prompt))
            .expect("the agent task spawns");
        let client_pool = LocalPool::new();
        client_pool
            .spawner()
            .spawn_local(async move {
                if let Err(error) = link.run(client_side).await {
                    eprintln!("client ended with {error}");
                }
            })
            .expect("the client task spawns");

        let mut world = Self {
            turns,
            screen,
            script,
            client_pool,
            agent_pool,
        };
        world.settle();
        world
    }

    fn settle(&mut self) {
        for _ in 0..16 {
            self.client_pool.run_until_stalled();
            self.agent_pool.run_until_stalled();
        }
    }
}

#[test]
fn attribution_what_the_agent_said_arrives_before_the_turn_it_said_it_in_ends() {
    let mut world = World::new(OnPrompt::Answer);

    world.turns.prompt(s1(), words("what is this"));
    world.settle();

    for list in world.screen.lists.all() {
        let Some(turn) = list.first() else {
            continue;
        };
        if turn.state != TurnState::Running {
            assert_eq!(turn.said.len(), 1, "the turn ended before its words");
        }
    }
    assert_eq!(
        world.screen.states(),
        vec![TurnState::Running, TurnState::Ended(StopReason::EndTurn)]
    );
}

#[test]
fn consent_a_choice_reaches_the_agent_as_that_option() {
    let mut world = World::new(OnPrompt::AskFirst);
    world.screen.on_questions(|questions, emit| {
        if let Some(question) = questions.first() {
            emit(Action::Choose(
                question.id.clone(),
                PermissionOptionId::new("allow"),
            ));
        }
    });

    world.turns.prompt(s1(), words("what is this"));
    world.settle();

    assert_eq!(
        *world
            .script
            .outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        vec![RequestPermissionOutcome::Selected(
            SelectedPermissionOutcome::new("allow")
        )]
    );
}

#[test]
fn one_turn_the_agent_sees_cancel_then_the_waiting_prompt_after_its_answer() {
    let mut world = World::new(OnPrompt::Stall);

    world.turns.prompt(s1(), words("first"));
    world.settle();
    world.turns.prompt(s1(), words("second"));
    world.settle();

    assert_eq!(
        *world
            .script
            .saw
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        vec!["first", "session/cancel", "second"]
    );
}
