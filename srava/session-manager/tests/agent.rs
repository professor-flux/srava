//! Session Manager against the real Agent Link and a scripted agent, in one
//! process, over the library's in-memory channel: what needs the connection
//! is tested here, every other rule on `step` and `panel`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol::schema::v1::{
    AgentCapabilities, InitializeRequest, InitializeResponse, ListSessionsRequest,
    ListSessionsResponse, LoadSessionRequest, LoadSessionResponse, NewSessionRequest,
    NewSessionResponse, SessionCapabilities, SessionInfo, SessionInfoUpdate,
    SessionListCapabilities, SessionNotification, SessionUpdate,
};
use agent_client_protocol::{Agent, Channel, ConnectionTo, Responder};
use futures::executor::LocalPool;
use futures::task::LocalSpawnExt as _;
use srava_agent_link::{AgentLink, Client};
use srava_session_manager::{
    Action, ChosenSession as _, Emit, Listing, Panel, SessionId, SessionManager, SessionsScreen,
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

/// The screen: every panel it was shown, and a way to act on it.
struct Screen {
    panels: Seen<Panel>,
    emit: Mutex<Option<Emit<Action>>>,
}

impl Screen {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            panels: Seen::new(),
            emit: Mutex::new(None),
        })
    }

    fn act(&self, action: Action) {
        let emit = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .expect("started");
        emit(action);
    }

    fn last(&self) -> Panel {
        self.panels.all().pop().expect("a panel was shown")
    }
}

impl SessionsScreen for Screen {
    fn start(&self, emit: Emit<Action>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }
    fn show(&self, panel: Panel) {
        self.panels.record(panel);
    }
}

type Cx = ConnectionTo<agent_client_protocol::Client>;

/// An agent that opens `s1`, `s2`, … in turn, lists one session, replays one
/// update on a load, and records every method it is asked.
async fn scripted_agent(side: Channel, lists: bool, asked: Seen<String>, opened_in: Seen<PathBuf>) {
    let opened = Arc::new(Mutex::new(0_u32));
    let (on_init, on_new, on_list, on_load) = (asked.clone(), asked.clone(), asked.clone(), asked);
    let result = Agent
        .builder()
        .name("scripted")
        .on_receive_request(
            async move |init: InitializeRequest,
                        responder: Responder<InitializeResponse>,
                        _: Cx| {
                on_init.record("initialize".to_owned());
                let mut sessions = SessionCapabilities::new();
                if lists {
                    sessions = sessions.list(SessionListCapabilities::new());
                }
                responder.respond(
                    InitializeResponse::new(init.protocol_version).agent_capabilities(
                        AgentCapabilities::new()
                            .load_session(true)
                            .session_capabilities(sessions),
                    ),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |new: NewSessionRequest, responder: Responder<NewSessionResponse>, _: Cx| {
                on_new.record("session/new".to_owned());
                opened_in.record(new.cwd);
                let n = {
                    let mut opened = opened.lock().unwrap_or_else(PoisonError::into_inner);
                    *opened += 1;
                    *opened
                };
                responder.respond(NewSessionResponse::new(format!("s{n}")))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_: ListSessionsRequest,
                        responder: Responder<ListSessionsResponse>,
                        _: Cx| {
                on_list.record("session/list".to_owned());
                responder.respond(ListSessionsResponse::new(vec![SessionInfo::new(
                    "old", "/work",
                )]))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |load: LoadSessionRequest,
                        responder: Responder<LoadSessionResponse>,
                        cx: Cx| {
                on_load.record("session/load".to_owned());
                cx.send_notification(SessionNotification::new(
                    load.session_id,
                    SessionUpdate::SessionInfoUpdate(
                        SessionInfoUpdate::new().title("said long ago".to_owned()),
                    ),
                ))?;
                responder.respond(LoadSessionResponse::new())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_to(side)
        .await;
    if let Err(error) = result {
        eprintln!("scripted agent ended with {error}");
    }
}

struct World {
    sessions: Arc<SessionManager>,
    screen: Arc<Screen>,
    asked: Seen<String>,
    /// The directory of each `session/new`, in order.
    opened_in: Seen<PathBuf>,
    client_pool: LocalPool,
    agent_pool: LocalPool,
}

impl World {
    fn new(lists: bool) -> Self {
        let (client_side, agent_side) = Channel::duplex();
        let link = Arc::new(Client::new());
        let screen = Screen::new();
        let sessions = SessionManager::new(
            Arc::clone(&link) as Arc<dyn AgentLink>,
            Arc::clone(&screen) as Arc<dyn SessionsScreen>,
            PathBuf::from("/work"),
        );
        let hearing = Arc::downgrade(&sessions);
        link.start(Arc::new(move |event| {
            if let Some(sessions) = hearing.upgrade() {
                sessions.heard(event);
            }
        }));
        let asked = Seen::new();
        let opened_in = Seen::new();

        let agent_pool = LocalPool::new();
        agent_pool
            .spawner()
            .spawn_local(scripted_agent(
                agent_side,
                lists,
                asked.clone(),
                opened_in.clone(),
            ))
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

        Self {
            sessions,
            screen,
            asked,
            opened_in,
            client_pool,
            agent_pool,
        }
    }

    /// Runs both sides until neither has anything left to do.
    fn settle(&mut self) {
        for _ in 0..16 {
            self.client_pool.run_until_stalled();
            self.agent_pool.run_until_stalled();
        }
    }

    fn watching(&self) -> Seen<Option<SessionId>> {
        let seen = Seen::new();
        let recording = seen.clone();
        self.sessions
            .watch(Arc::new(move |current| recording.record(current)));
        seen
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "what `watch` reports, spelled short"
)]
fn s(id: &str) -> Option<SessionId> {
    Some(SessionId::new(id))
}

#[test]
fn addressing_watch_reports_the_current_session_at_once_then_each_change() {
    let mut world = World::new(false);
    let seen = world.watching();
    assert_eq!(seen.all(), vec![None], "not reported at once");

    world.settle();
    assert_eq!(
        seen.all(),
        vec![None, s("s1")],
        "the session opened on Ready"
    );

    world.screen.act(Action::New);
    world.settle();
    assert_eq!(seen.all(), vec![None, s("s1"), s("s2")]);

    world.screen.act(Action::Choose(SessionId::new("s1")));
    assert_eq!(seen.all(), vec![None, s("s1"), s("s2"), s("s1")]);
}

#[test]
fn addressing_a_listener_may_act_from_inside_watch() {
    let mut world = World::new(false);
    let screen = Arc::clone(&world.screen);
    let seen = Seen::new();
    let recording = seen.clone();
    world
        .sessions
        .watch(Arc::new(move |current: Option<SessionId>| {
            recording.record(current.clone());
            // From inside the report: back to s1 whenever s2 becomes current.
            if current == s("s2") {
                screen.act(Action::Choose(SessionId::new("s1")));
            }
        }));
    world.settle();

    world.screen.act(Action::New);
    world.settle();

    assert_eq!(seen.all(), vec![None, s("s1"), s("s2"), s("s1")]);
}

#[test]
fn addressing_ensure_opens_a_session_that_watch_then_reports() {
    let mut world = World::new(false);
    let seen = world.watching();
    world.settle();

    world.sessions.ensure();
    world.settle();
    assert_eq!(
        seen.all(),
        vec![None, s("s1")],
        "ensure acted with one current"
    );
}

#[test]
fn addressing_an_ensure_after_the_agent_left_is_told_it_is_gone() {
    let mut world = World::new(false);
    let seen = world.watching();
    let told = Seen::new();
    let telling = told.clone();
    world
        .sessions
        .unopened(Arc::new(move |why| telling.record(why)));
    world.settle();

    world.sessions.heard(srava_agent_link::Event::Left);
    world.sessions.ensure();
    world.settle();

    assert_eq!(told.all(), vec![srava_session_manager::Unopened::AgentGone]);
    assert_eq!(seen.all(), vec![None, s("s1"), None]);
}

#[test]
fn addressing_the_agent_leaving_reports_none() {
    let mut world = World::new(false);
    let seen = world.watching();
    world.settle();

    drop(std::mem::replace(&mut world.agent_pool, LocalPool::new()));
    world.settle();

    assert_eq!(seen.all().last(), Some(&None));
}

#[test]
fn carried_a_list_the_agent_answers_reaches_the_screen() {
    let mut world = World::new(true);
    world.settle();

    world.screen.act(Action::List);
    assert!(world.screen.last().asking, "the wait is not shown");
    world.settle();

    let Listing::Listed(sessions, more) = world.screen.last().listing else {
        panic!("listed: {:?}", world.screen.last());
    };
    assert_eq!(sessions[0].session_id, SessionId::new("old"));
    assert!(!more);
    assert!(!world.screen.last().asking);
}

#[test]
fn carried_a_loaded_sessions_replay_reaches_the_panel_as_its_info() {
    let mut world = World::new(false);
    world.settle();

    world.screen.act(Action::Load(SessionId::new("old")));
    world.settle();

    let panel = world.screen.last();
    assert_eq!(panel.current, s("old"));
    let old = panel
        .open
        .iter()
        .find(|open| open.id == SessionId::new("old"))
        .expect("loaded");
    assert_eq!(old.info.title.value(), Some(&"said long ago".to_owned()));
}

#[test]
fn capability_an_agent_without_list_is_never_sent_session_list() {
    let mut world = World::new(false);
    world.settle();

    world.screen.act(Action::List);
    world.settle();

    assert!(!world.asked.all().contains(&"session/list".to_owned()));
    assert!(world.screen.last().refused.is_some(), "refused silently");
}

#[test]
fn choosing_sends_nothing_to_the_agent() {
    let mut world = World::new(false);
    world.settle();
    world.screen.act(Action::New);
    world.settle();
    let before = world.asked.all();

    world.screen.act(Action::Choose(SessionId::new("s1")));
    world.settle();

    assert_eq!(world.asked.all(), before);
    assert_eq!(world.screen.last().current, s("s1"));
}

#[test]
fn a_new_session_opens_in_the_folder_last_given() {
    let mut world = World::new(false);
    world.settle();

    world.sessions.directory(PathBuf::from("/two"));
    world.screen.act(Action::New);
    world.settle();

    assert_eq!(
        world.opened_in.all(),
        vec![PathBuf::from("/work"), PathBuf::from("/two")],
        "open sessions keep theirs; the next one takes the new folder"
    );
}
