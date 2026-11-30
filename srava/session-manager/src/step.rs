//! One pure function: state × (`Action` | `Event` | `Reply`) → state ×
//! requests to send. Every rule of Session Manager is here or in `panel`.

use std::path::PathBuf;

use agent_client_protocol_schema::v1::{
    AgentResponse, ClientRequest, CloseSessionRequest, ListSessionsRequest, LoadSessionRequest,
    NewSessionRequest, ResumeSessionRequest, SessionUpdate,
};
use srava_agent_link::link::Error;
use srava_agent_link::{Event, Reply};

use crate::contract::{Action, SessionId, Unopened};
use crate::panel::MOST;
use crate::state::{Agent, Ensure, Listed, Replayed, State, Supports, Wait, told};

/// What happened.
#[derive(Debug)]
pub(crate) enum Input {
    Action(Action),
    /// A session is wanted current.
    Ensure,
    /// New sessions open here from now on.
    Directory(Folder),
    Event(Event),
    /// A reply, read as the answer to the request it was sent for.
    Reply(Sent, Reply),
}

/// A folder, which a `Debug` never shows: a path names a person's work.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Folder(PathBuf);

impl std::fmt::Debug for Folder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Folder").finish_non_exhaustive()
    }
}

impl From<PathBuf> for Folder {
    fn from(path: PathBuf) -> Self {
        Self(path)
    }
}

/// The request a reply answers, fixed when it is sent: ACP's answers share
/// shapes, so a reply read by its shape alone can be taken for another's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sent {
    New,
    Load(SessionId),
    Resume(SessionId),
    Close(SessionId),
    List,
    /// A further page, of the listing named by its `listing_id`: a reply
    /// naming a listing no longer current is stale (`replied`).
    More(u64),
}

/// A request to send, and what its reply will answer.
#[derive(Debug)]
pub(crate) struct Request {
    pub(crate) request: ClientRequest,
    pub(crate) sent: Sent,
}

pub(crate) fn step(state: &mut State, input: Input) -> Vec<Request> {
    match input {
        Input::Action(action) => act(state, action),
        Input::Ensure => ensure(state),
        Input::Directory(Folder(cwd)) => {
            state.cwd = cwd;
            Vec::new()
        }
        Input::Event(event) => heard(state, event),
        Input::Reply(sent, reply) => {
            state.out = state.out.saturating_sub(1);
            if sent == Sent::New {
                state.opening = state.opening.saturating_sub(1);
            }
            replied(state, sent, reply);
            Vec::new()
        }
    }
}

/// `New` without a person asking, when no session is current: sent only
/// once the agent is ready, and not while a session is already on its way.
/// The wait it starts ends in `settle`.
fn ensure(state: &mut State) -> Vec<Request> {
    if state.current().is_some() {
        return Vec::new();
    }
    if state.ensure == Ensure::Idle {
        state.waits += 1;
        state.ensure = Ensure::Waiting { why: None };
    }
    match state.agent {
        Agent::Ready(_) if state.opening == 0 => vec![open_new(state)],
        Agent::Starting | Agent::Ready(_) | Agent::Left => Vec::new(),
    }
}

/// A `session/new` in the directory Session Manager was last given.
fn open_new(state: &mut State) -> Request {
    state.out += 1;
    state.opening += 1;
    Request {
        request: ClientRequest::NewSessionRequest(NewSessionRequest::new(state.cwd.clone())),
        sent: Sent::New,
    }
}

/// What a person did: checked against what the agent supports before any
/// request is built.
fn act(state: &mut State, action: Action) -> Vec<Request> {
    // `List` is not a person asking for something; the screen sends it on
    // its own each time it opens (`design.md` §1), and that must not wipe a
    // refusal the person has not yet had a chance to see.
    if !matches!(action, Action::List) {
        state.refused = None;
    }
    if let Action::Choose(id) = action {
        // Nothing is sent. After `Left` nothing is open, and like every
        // action it is refused; a session not open is not one a person can
        // be working in.
        if state.agent == Agent::Left {
            state.refused = Some(GONE.to_owned());
        } else if state.is_open(&id) {
            state.set_current(Some(id));
        } else {
            state.refused = Some(NOT_OPEN.to_owned());
        }
        return Vec::new();
    }
    let supports = match state.agent {
        Agent::Ready(supports) => supports,
        Agent::Starting => {
            state.refused = Some(NOT_READY.to_owned());
            return Vec::new();
        }
        Agent::Left => {
            state.refused = Some(GONE.to_owned());
            return Vec::new();
        }
    };
    if !supports.allows(&action) {
        state.refused = Some(unsupported(&action).to_owned());
        return Vec::new();
    }
    let request = match action {
        Action::List => {
            state.listing_id += 1;
            state.pages = 1;
            Request {
                request: ClientRequest::ListSessionsRequest(ListSessionsRequest::new()),
                sent: Sent::List,
            }
        }
        Action::More => return ask_more(state),
        Action::New => return vec![open_new(state)],
        Action::Load(id) => {
            // A second `session/load` of one already loading would race its
            // reply for the entry holding the replay, losing it.
            if state.loading.iter().any(|(loading, _)| *loading == id) {
                state.refused = Some(LOADING.to_owned());
                return Vec::new();
            }
            // The replay arrives before the answer, and is this session's
            // info from the start.
            let cwd = state.cwd_of(&id);
            state.loading.push((id.clone(), Replayed::default()));
            Request {
                request: ClientRequest::LoadSessionRequest(LoadSessionRequest::new(
                    id.clone(),
                    cwd,
                )),
                sent: Sent::Load(id),
            }
        }
        Action::Resume(id) => {
            let cwd = state.cwd_of(&id);
            Request {
                request: ClientRequest::ResumeSessionRequest(ResumeSessionRequest::new(
                    id.clone(),
                    cwd,
                )),
                sent: Sent::Resume(id),
            }
        }
        Action::Close(id) => Request {
            request: ClientRequest::CloseSessionRequest(CloseSessionRequest::new(id.clone())),
            sent: Sent::Close(id),
        },
        Action::Choose(_) => return Vec::new(),
    };
    state.out += 1;
    vec![request]
}

/// A further page, for the listing on the panel now: reveals a page of what
/// is already held, asking the agent only when that is not enough to fill
/// it.
///
/// Not gated on the agent's cursor alone: an answer larger than one page
/// (`panel::MOST`) already holds sessions a person cannot see, and revealing
/// those needs no request.
fn ask_more(state: &mut State) -> Vec<Request> {
    let Listed::Answered { sessions, cursor } = &state.listed else {
        state.refused = Some(NO_LISTING.to_owned());
        return Vec::new();
    };
    state.pages += 1;
    let window = state.pages.saturating_mul(MOST);
    if sessions.len() >= window {
        return Vec::new();
    }
    let Some(cursor) = cursor.clone() else {
        return Vec::new();
    };
    state.out += 1;
    vec![Request {
        request: ClientRequest::ListSessionsRequest(ListSessionsRequest::new().cursor(cursor)),
        sent: Sent::More(state.listing_id),
    }]
}

/// What the agent reported.
fn heard(state: &mut State, event: Event) -> Vec<Request> {
    match event {
        Event::Ready(ready) => {
            state.agent = Agent::Ready(Supports::of(&ready));
            // A session in the directory srava was started for, so a person
            // has somewhere to ask the moment the agent can hear them.
            vec![open_new(state)]
        }
        Event::Updated(notification) => {
            let notification = *notification;
            // A session being loaded: the agent is replaying its
            // conversation, and all of it is kept, as that session's.
            // Otherwise only what the panel draws of a session is held; the
            // rest is the running turn's (Turn View's), and is not kept here.
            state.replayed(&notification.session_id, &notification.update);
            if let SessionUpdate::SessionInfoUpdate(update) = notification.update
                && let Some(info) = state.info_of(&notification.session_id)
            {
                told(info, update);
            }
            Vec::new()
        }
        Event::Left => {
            state.agent = Agent::Left;
            state.forget_all();
            Vec::new()
        }
        // A question is a turn's, and what cannot be read is not an update
        // a session's info can hold.
        Event::Asked(..) | Event::Unnamed(..) => Vec::new(),
    }
}

/// What a request came to, read as the answer to the request it was sent
/// for.
fn replied(state: &mut State, sent: Sent, reply: Reply) {
    if let Sent::Load(id) = &sent {
        let replayed = state
            .loading
            .iter()
            .position(|(loading, _)| loading == id)
            .map(|index| state.loading.remove(index).1);
        if matches!(reply, Reply::Answered(_) | Reply::Unnamed(_)) {
            state.opened(id.clone(), replayed.unwrap_or_default());
            state.set_current(Some(id.clone()));
            return;
        }
    }
    // A page asked of an earlier listing: a fresher `List` has since been
    // sent, so this page is nobody's to append (`listing_id`).
    if let Sent::More(asked) = &sent {
        if *asked == state.listing_id {
            more_replied(state, reply);
        }
        return;
    }
    let new = sent == Sent::New;
    match (sent, reply) {
        (Sent::List, reply) => state.listed = listed(reply),
        (Sent::New, Reply::Answered(answer)) => {
            if let AgentResponse::NewSessionResponse(opened) = *answer {
                state.opened(opened.session_id.clone(), Replayed::default());
                state.set_current(Some(opened.session_id));
            } else {
                state.refused = Some(UNREADABLE_NEW.to_owned());
                opening_failed(state, Unopened::Unreadable);
            }
        }
        // The agent opened one, but which is not known.
        (Sent::New, Reply::Unnamed(_)) => {
            state.refused = Some(UNREADABLE_NEW.to_owned());
            opening_failed(state, Unopened::Unreadable);
        }
        // Their answer names no session and carries no replay: an
        // already-open session keeps what was known of it, each field as
        // last set; one this run has not opened yet starts blank.
        (Sent::Resume(id), Reply::Answered(_) | Reply::Unnamed(_)) => {
            if !state.is_open(&id) {
                state.opened(id.clone(), Replayed::default());
            }
            state.set_current(Some(id));
        }
        (Sent::Close(id), Reply::Answered(_) | Reply::Unnamed(_)) => state.closed(&id),
        (_, Reply::Refused(error)) => {
            state.refused = Some(refusal(&error));
            if new {
                opening_failed(state, Unopened::refused(&error));
            }
        }
        (_, Reply::Unanswered) => {
            state.refused = Some(LEFT.to_owned());
            if new {
                opening_failed(state, Unopened::AgentGone);
            }
        }
        // Both handled above, before this match: kept only for exhaustiveness.
        (Sent::Load(_) | Sent::More(_), Reply::Answered(_) | Reply::Unnamed(_)) => {}
    }
}

/// A further page's reply, appended to the listing it continues. A stale
/// reply — for a listing no longer current — never reaches here
/// (`replied`).
fn more_replied(state: &mut State, reply: Reply) {
    match reply {
        Reply::Answered(answer) => match *answer {
            AgentResponse::ListSessionsResponse(list) => {
                if let Listed::Answered { sessions, cursor } = &mut state.listed {
                    sessions.extend(list.sessions);
                    *cursor = list.next_cursor;
                }
            }
            _ => state.refused = Some(UNREADABLE_LIST.to_owned()),
        },
        Reply::Unnamed(_) => state.refused = Some(UNREADABLE_LIST.to_owned()),
        Reply::Refused(error) => state.refused = Some(refusal(&error)),
        Reply::Unanswered => state.refused = Some(LEFT.to_owned()),
    }
}

/// Why a `session/new` failed, kept for the `ensure` waiting on it.
fn opening_failed(state: &mut State, why: Unopened) {
    if let Ensure::Waiting { why: last } = &mut state.ensure {
        *last = Some(why);
    }
}

/// Whether a waiting `ensure` has ended with none opened, and why; clears
/// the wait when it has ended either way. Pure: called after every step.
///
/// It waits while the agent starts and while a `session/new` is on its
/// way; a session current ends it with nothing to report, since `watch`
/// reports that.
pub(crate) fn settle(state: &mut State) -> Option<(Wait, Unopened)> {
    let Ensure::Waiting { why } = std::mem::take(&mut state.ensure) else {
        return None;
    };
    if state.current().is_some() {
        return None;
    }
    let ended = match state.agent {
        Agent::Left => Unopened::AgentGone,
        // Every failing `session/new` arm records why; an answer that
        // opened nothing and named no reason is one that could not be read.
        Agent::Ready(_) if state.opening == 0 => why.unwrap_or(Unopened::Unreadable),
        Agent::Starting | Agent::Ready(_) => {
            state.ensure = Ensure::Waiting { why };
            return None;
        }
    };
    Some((state.waits, ended))
}

/// Whether a later wait has begun since `wait` ended: its report would
/// then fail a prompt that the later wait may yet answer, so it is not
/// told, and the later wait's end answers both.
pub(crate) const fn superseded(state: &State, wait: Wait) -> bool {
    state.waits > wait
}

/// A `session/list` reply, as what a panel can say of the agent's sessions.
fn listed(reply: Reply) -> Listed {
    match reply {
        Reply::Answered(answer) => match *answer {
            AgentResponse::ListSessionsResponse(list) => Listed::Answered {
                cursor: list.next_cursor,
                sessions: list.sessions,
            },
            _ => Listed::Failed(UNREADABLE_LIST.to_owned()),
        },
        Reply::Unnamed(_) => Listed::Failed(UNREADABLE_LIST.to_owned()),
        Reply::Refused(error) => Listed::Failed(refusal(&error)),
        Reply::Unanswered => Listed::Failed(LEFT.to_owned()),
    }
}

const NOT_READY: &str = "the agent is not ready";
const GONE: &str = "the agent has left";
const NOT_OPEN: &str = "that session is not open";
const LOADING: &str = "that session is already loading";
const LEFT: &str = "the agent left before answering";
const UNREADABLE_NEW: &str = "the agent opened a session, but its answer could not be read";
const UNREADABLE_LIST: &str = "the agent's list of sessions could not be read";
const NO_LISTING: &str = "there is no listing to ask for more of";

/// Why an action the agent does not support was not sent.
const fn unsupported(action: &Action) -> &'static str {
    match action {
        Action::List | Action::More => "this agent does not list its sessions",
        Action::Load(_) => "this agent does not load sessions",
        Action::Resume(_) => "this agent does not resume sessions",
        Action::Close(_) => "this agent does not close sessions",
        Action::New | Action::Choose(_) => "",
    }
}

/// Why the agent refused, in its code and message, never its data: the
/// data is the agent's, and may hold a person's words.
pub(crate) fn refusal(error: &Error) -> String {
    if error.message.trim().is_empty() {
        format!("the agent refused (code {})", i32::from(error.code))
    } else {
        error.message.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use agent_client_protocol_schema::ProtocolVersion;
    use agent_client_protocol_schema::v1::{
        AgentCapabilities, AgentResponse, CloseSessionResponse, ContentBlock, ContentChunk,
        InitializeResponse, ListSessionsResponse, LoadSessionResponse, NewSessionResponse,
        ResumeSessionResponse, SessionCapabilities, SessionCloseCapabilities, SessionInfo,
        SessionInfoUpdate, SessionListCapabilities, SessionNotification, SessionResumeCapabilities,
        SessionUpdate,
    };
    use agent_client_protocol_schema::{IntoMaybeUndefined, MaybeUndefined};

    use super::*;
    use crate::contract::{ErrorCode, Unopened};

    /// Why a wait ended with none opened, without which wait it was.
    fn settled(state: &mut State) -> Option<Unopened> {
        settle(state).map(|(_, why)| why)
    }

    fn id(name: &str) -> SessionId {
        SessionId::new(name)
    }

    /// An agent that supports what it is told to, and `session/new`.
    fn ready(supports: &[&str]) -> Input {
        let has = |what: &str| supports.contains(&what);
        let mut sessions = SessionCapabilities::new();
        if has("list") {
            sessions = sessions.list(SessionListCapabilities::new());
        }
        if has("resume") {
            sessions = sessions.resume(SessionResumeCapabilities::new());
        }
        if has("close") {
            sessions = sessions.close(SessionCloseCapabilities::new());
        }
        Input::Event(Event::Ready(Box::new(
            InitializeResponse::new(ProtocolVersion::V1).agent_capabilities(
                AgentCapabilities::new()
                    .load_session(has("load"))
                    .session_capabilities(sessions),
            ),
        )))
    }

    fn answered(sent: Sent, response: AgentResponse) -> Input {
        Input::Reply(sent, Reply::Answered(Box::new(response)))
    }

    fn refused(sent: Sent, message: &str) -> Input {
        Input::Reply(sent, Reply::Refused(Error::new(-32000, message)))
    }

    fn update(session: &str, text: &str) -> Input {
        Input::Event(Event::Updated(Box::new(SessionNotification::new(
            id(session),
            chunk(text),
        ))))
    }

    fn chunk(text: &str) -> SessionUpdate {
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(text)))
    }

    fn titled(title: impl IntoMaybeUndefined<String>) -> SessionUpdate {
        SessionUpdate::SessionInfoUpdate(SessionInfoUpdate::new().title(title))
    }

    fn state() -> State {
        State::new(PathBuf::from("/work"))
    }

    /// Ready, with the session opened on it answered as `s1`.
    fn with_s1(supports: &[&str]) -> State {
        let mut state = state();
        step(&mut state, ready(supports));
        step(
            &mut state,
            answered(
                Sent::New,
                AgentResponse::NewSessionResponse(NewSessionResponse::new(id("s1"))),
            ),
        );
        state
    }

    fn one(requests: Vec<Request>) -> Request {
        assert_eq!(requests.len(), 1, "{requests:?}");
        requests.into_iter().next().expect("one request")
    }

    #[test]
    fn addressing_ready_opens_a_session_in_the_directory_and_makes_it_current() {
        let mut state = state();

        let request = one(step(&mut state, ready(&[])));
        let ClientRequest::NewSessionRequest(new) = &request.request else {
            panic!("Ready opens a session: {:?}", request.request);
        };
        assert_eq!(new.cwd, PathBuf::from("/work"));
        assert_eq!(request.sent, Sent::New);
        assert_eq!(state.current(), None, "current before the agent answered");

        step(
            &mut state,
            answered(
                Sent::New,
                AgentResponse::NewSessionResponse(NewSessionResponse::new(id("s1"))),
            ),
        );
        assert_eq!(state.current(), Some(&id("s1")));
        assert!(state.is_open(&id("s1")));
    }

    #[test]
    fn addressing_a_session_opened_by_load_or_resume_becomes_current() {
        let mut state = with_s1(&["load", "resume"]);

        step(&mut state, Input::Action(Action::Load(id("s2"))));
        step(
            &mut state,
            answered(
                Sent::Load(id("s2")),
                AgentResponse::LoadSessionResponse(LoadSessionResponse::new()),
            ),
        );
        assert_eq!(state.current(), Some(&id("s2")));

        step(&mut state, Input::Action(Action::Resume(id("s3"))));
        step(
            &mut state,
            answered(
                Sent::Resume(id("s3")),
                AgentResponse::ResumeSessionResponse(ResumeSessionResponse::new()),
            ),
        );
        assert_eq!(state.current(), Some(&id("s3")));
        assert!(state.is_open(&id("s2")), "opening another closed none");
    }

    #[test]
    fn addressing_a_refused_open_leaves_the_current_session_as_it_was() {
        let mut state = with_s1(&["load"]);

        step(&mut state, Input::Action(Action::Load(id("gone"))));
        step(
            &mut state,
            refused(Sent::Load(id("gone")), "no such session"),
        );

        assert_eq!(state.current(), Some(&id("s1")));
        assert!(!state.is_open(&id("gone")));
    }

    #[test]
    fn addressing_closing_the_current_session_leaves_none_current() {
        let mut state = with_s1(&["close"]);

        step(&mut state, Input::Action(Action::Close(id("s1"))));
        assert_eq!(
            state.current(),
            Some(&id("s1")),
            "closed before the agent answered"
        );
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );
        assert_eq!(state.current(), None);
        assert!(!state.is_open(&id("s1")));
    }

    #[test]
    fn addressing_closing_another_session_leaves_the_current_one() {
        let mut state = with_s1(&["close", "resume"]);
        step(&mut state, Input::Action(Action::Resume(id("s2"))));
        step(
            &mut state,
            answered(
                Sent::Resume(id("s2")),
                AgentResponse::ResumeSessionResponse(ResumeSessionResponse::new()),
            ),
        );

        step(&mut state, Input::Action(Action::Close(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );
        assert_eq!(state.current(), Some(&id("s2")));
    }

    #[test]
    fn addressing_the_agent_leaving_leaves_none_current() {
        let mut state = with_s1(&[]);

        step(&mut state, Input::Event(Event::Left));

        assert_eq!(state.current(), None);
        assert!(state.open().is_empty());
    }

    #[test]
    fn carried_an_empty_list_and_a_failed_list_are_different() {
        let mut empty = with_s1(&["list"]);
        step(&mut empty, Input::Action(Action::List));
        step(
            &mut empty,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(Vec::new())),
            ),
        );

        let mut failed = with_s1(&["list"]);
        step(&mut failed, Input::Action(Action::List));
        step(&mut failed, refused(Sent::List, "cannot list"));

        assert!(matches!(
            &empty.listed,
            Listed::Answered { sessions, .. } if sessions.is_empty()
        ));
        assert!(matches!(&failed.listed, Listed::Failed(why) if why == "cannot list"));
    }

    #[test]
    fn carried_a_list_the_agent_answers_is_kept_whole() {
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(
                    ListSessionsResponse::new(vec![SessionInfo::new(id("old"), "/else")])
                        .next_cursor("page-2"),
                ),
            ),
        );
        let Listed::Answered { sessions, cursor } = &state.listed else {
            panic!("listed: {:?}", state.listed);
        };
        assert_eq!(sessions[0].session_id, id("old"));
        assert_eq!(cursor.as_deref(), Some("page-2"));
    }

    #[test]
    fn capability_more_is_refused_unless_the_agent_lists() {
        let mut state = with_s1(&[]);

        let sent = step(&mut state, Input::Action(Action::More));

        assert!(sent.is_empty());
        assert_eq!(
            state.refused.as_deref(),
            Some("this agent does not list its sessions")
        );
    }

    #[test]
    fn paging_more_with_nothing_listed_is_refused() {
        let mut state = with_s1(&["list"]);

        let sent = step(&mut state, Input::Action(Action::More));

        assert!(sent.is_empty());
        assert_eq!(state.refused.as_deref(), Some(NO_LISTING));
    }

    #[test]
    fn paging_choosing_more_asks_for_the_next_page_with_its_cursor() {
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(
                    ListSessionsResponse::new(vec![SessionInfo::new(id("s2"), "/work")])
                        .next_cursor("page-2"),
                ),
            ),
        );

        let request = one(step(&mut state, Input::Action(Action::More)));

        let ClientRequest::ListSessionsRequest(list) = request.request else {
            panic!("a list request: {request:?}");
        };
        assert_eq!(list.cursor.as_deref(), Some("page-2"));
        assert_eq!(request.sent, Sent::More(state.listing_id));
    }

    #[test]
    fn paging_a_further_page_is_appended_newest_first() {
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(
                    ListSessionsResponse::new(vec![SessionInfo::new(id("s2"), "/work")])
                        .next_cursor("page-2"),
                ),
            ),
        );
        let request = one(step(&mut state, Input::Action(Action::More)));

        step(
            &mut state,
            answered(
                request.sent,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("s3"), "/work"),
                ])),
            ),
        );

        let Listed::Answered { sessions, cursor } = &state.listed else {
            panic!("listed: {:?}", state.listed);
        };
        let ids: Vec<_> = sessions.iter().map(|s| s.session_id.clone()).collect();
        assert_eq!(ids, [id("s2"), id("s3")]);
        assert_eq!(cursor, &None, "the second page said nothing more was left");
    }

    /// A page asked of one listing must not land on a later one: the screen
    /// reopening (or a person hitting Refresh) can send a fresh `List`
    /// before an outstanding `More`'s answer comes back.
    #[test]
    fn paging_a_stale_pages_answer_is_not_appended_once_a_fresh_list_has_begun() {
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(
                    ListSessionsResponse::new(vec![SessionInfo::new(id("old"), "/work")])
                        .next_cursor("page-2"),
                ),
            ),
        );
        let more = one(step(&mut state, Input::Action(Action::More)));

        // A fresh List begins before the page it asked for comes back, and
        // answers with an entirely different list.
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("new"), "/work"),
                ])),
            ),
        );

        // The stale page arrives last.
        step(
            &mut state,
            answered(
                more.sent,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("stale"), "/work"),
                ])),
            ),
        );

        let Listed::Answered { sessions, .. } = &state.listed else {
            panic!("listed: {:?}", state.listed);
        };
        let ids: Vec<_> = sessions.iter().map(|s| s.session_id.clone()).collect();
        assert_eq!(
            ids,
            [id("new")],
            "a stale page was appended to a fresher list"
        );
    }

    /// An answer larger than one page already holds sessions nobody can see:
    /// revealing them needs no request, since the agent has already sent
    /// them.
    #[test]
    fn paging_more_reveals_what_is_already_held_before_asking_the_agent() {
        let sessions: Vec<_> = (0..25)
            .map(|n| SessionInfo::new(id(&format!("s{n}")), "/work"))
            .collect();
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(sessions)),
            ),
        );

        let sent = step(&mut state, Input::Action(Action::More));

        assert!(
            sent.is_empty(),
            "the agent gave no cursor, but was asked again anyway"
        );
        assert_eq!(state.pages, 2);
    }

    #[test]
    fn paging_more_does_not_ask_again_when_enough_is_already_held() {
        let sessions: Vec<_> = (0..45)
            .map(|n| SessionInfo::new(id(&format!("s{n}")), "/work"))
            .collect();
        let mut state = with_s1(&["list"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(
                    ListSessionsResponse::new(sessions).next_cursor("page-3"),
                ),
            ),
        );

        let sent = step(&mut state, Input::Action(Action::More));

        assert!(
            sent.is_empty(),
            "45 sessions were already held, enough for a second page without asking"
        );
        assert_eq!(state.pages, 2);
    }

    /// `session/load` and `session/resume` name the session it already
    /// works in: sending srava's own `cwd` instead would ask the agent to
    /// move a session it never asked to move.
    #[test]
    fn carried_loading_a_listed_session_sends_its_own_cwd() {
        let mut state = with_s1(&["list", "load"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("s2"), "/elsewhere"),
                ])),
            ),
        );

        let request = one(step(&mut state, Input::Action(Action::Load(id("s2")))));

        let ClientRequest::LoadSessionRequest(load) = request.request else {
            panic!("a load request: {request:?}");
        };
        assert_eq!(load.cwd, PathBuf::from("/elsewhere"));
    }

    #[test]
    fn carried_resuming_a_listed_session_sends_its_own_cwd() {
        let mut state = with_s1(&["list", "resume"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("s2"), "/elsewhere"),
                ])),
            ),
        );

        let request = one(step(&mut state, Input::Action(Action::Resume(id("s2")))));

        let ClientRequest::ResumeSessionRequest(resume) = request.request else {
            panic!("a resume request: {request:?}");
        };
        assert_eq!(resume.cwd, PathBuf::from("/elsewhere"));
    }

    #[test]
    fn a_new_session_opens_in_the_folder_last_given() {
        let mut state = with_s1(&["load"]);

        assert!(step(&mut state, Input::Directory(PathBuf::from("/two").into())).is_empty());
        let request = one(step(&mut state, Input::Action(Action::New)));

        let ClientRequest::NewSessionRequest(new) = request.request else {
            panic!("a new request: {request:?}");
        };
        assert_eq!(new.cwd, PathBuf::from("/two"));
    }

    #[test]
    fn a_folder_given_never_appears_in_debug() {
        let input = Input::Directory(PathBuf::from("/secret/work").into());

        assert!(!format!("{input:?}").contains("secret"));
    }

    #[test]
    fn a_load_of_a_session_never_listed_uses_the_folder_last_given() {
        let mut state = with_s1(&["load"]);
        step(&mut state, Input::Directory(PathBuf::from("/two").into()));

        let request = one(step(&mut state, Input::Action(Action::Load(id("never")))));

        let ClientRequest::LoadSessionRequest(load) = request.request else {
            panic!("a load request: {request:?}");
        };
        assert_eq!(load.cwd, PathBuf::from("/two"));
    }

    /// A session this run never listed has no recorded `cwd`: srava's own is
    /// the only one there is to send.
    #[test]
    fn loading_a_session_never_listed_falls_back_to_sravas_cwd() {
        let mut state = with_s1(&["load"]);

        let request = one(step(&mut state, Input::Action(Action::Load(id("never")))));

        let ClientRequest::LoadSessionRequest(load) = request.request else {
            panic!("a load request: {request:?}");
        };
        assert_eq!(load.cwd, PathBuf::from("/work"));
    }

    #[test]
    fn carried_a_loaded_sessions_replay_is_its_info() {
        let mut state = with_s1(&["load"]);

        step(&mut state, Input::Action(Action::Load(id("s2"))));
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s2"),
                titled("replayed title".to_owned()),
            )))),
        );
        step(
            &mut state,
            answered(
                Sent::Load(id("s2")),
                AgentResponse::LoadSessionResponse(LoadSessionResponse::new()),
            ),
        );

        let open = state
            .open()
            .iter()
            .find(|open| open.id == id("s2"))
            .expect("loaded");
        assert_eq!(
            open.info.title,
            MaybeUndefined::Value("replayed title".to_owned())
        );
    }

    #[test]
    fn carried_a_loaded_sessions_replay_is_kept_whole_and_in_order() {
        use agent_client_protocol_schema::v1::{ContentBlock, ContentChunk};

        let mut state = with_s1(&["load"]);
        step(&mut state, Input::Action(Action::Load(id("s2"))));
        let asked = SessionUpdate::UserMessageChunk(ContentChunk::new(ContentBlock::from("asked")));
        let said = SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("said")));
        for update in [asked.clone(), titled("t".to_owned()), said.clone()] {
            step(
                &mut state,
                Input::Event(Event::Updated(Box::new(SessionNotification::new(
                    id("s2"),
                    update,
                )))),
            );
        }
        step(
            &mut state,
            answered(
                Sent::Load(id("s2")),
                AgentResponse::LoadSessionResponse(LoadSessionResponse::new()),
            ),
        );
        // What the agent sends once it is loaded is a turn's, not the replay.
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s2"),
                said.clone(),
            )))),
        );

        let open = state
            .open()
            .iter()
            .find(|open| open.id == id("s2"))
            .expect("loaded");
        assert_eq!(&*open.replay, &[asked, titled("t".to_owned()), said]);
        let fresh = state
            .open()
            .iter()
            .find(|open| open.id == id("s1"))
            .expect("opened new");
        assert!(fresh.replay.is_empty(), "a new session replays nothing");
    }

    #[test]
    fn carried_an_open_sessions_info_is_each_field_as_last_set() {
        let mut state = with_s1(&[]);
        for update in [
            titled("first".to_owned()),
            SessionUpdate::SessionInfoUpdate(
                SessionInfoUpdate::new().updated_at("2026-09-24T00:00:00Z".to_owned()),
            ),
            chunk("streamed"),
        ] {
            step(
                &mut state,
                Input::Event(Event::Updated(Box::new(SessionNotification::new(
                    id("s1"),
                    update,
                )))),
            );
        }
        let info = &state.open()[0].info;
        assert_eq!(
            info.title,
            MaybeUndefined::Value("first".to_owned()),
            "a later update without a title cleared it"
        );
        assert_eq!(
            info.updated_at,
            MaybeUndefined::Value("2026-09-24T00:00:00Z".to_owned())
        );
    }

    #[test]
    fn carried_a_title_set_to_null_is_cleared() {
        let mut state = with_s1(&[]);
        for update in [
            titled("first".to_owned()),
            titled(MaybeUndefined::<String>::Null),
        ] {
            step(
                &mut state,
                Input::Event(Event::Updated(Box::new(SessionNotification::new(
                    id("s1"),
                    update,
                )))),
            );
        }
        assert_eq!(state.open()[0].info.title, MaybeUndefined::Null);
    }

    /// Resuming an already-open session names it, but its reply carries no
    /// replay: what was already known of it — each field as last set — must
    /// survive, not reset to an empty `SessionInfoUpdate`.
    #[test]
    fn carried_resuming_an_already_open_session_keeps_its_known_info() {
        let mut state = with_s1(&["resume"]);
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s1"),
                titled("first".to_owned()),
            )))),
        );

        step(&mut state, Input::Action(Action::Resume(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Resume(id("s1")),
                AgentResponse::ResumeSessionResponse(ResumeSessionResponse::new()),
            ),
        );

        assert_eq!(
            state.open()[0].info.title,
            MaybeUndefined::Value("first".to_owned()),
            "resuming an already-open session wiped its known info"
        );
    }

    #[test]
    fn carried_a_second_load_of_a_session_loading_sends_nothing_and_keeps_its_replay() {
        let mut state = with_s1(&["load"]);
        one(step(&mut state, Input::Action(Action::Load(id("s2")))));

        let again = step(&mut state, Input::Action(Action::Load(id("s2"))));
        assert!(again.is_empty(), "a second session/load was sent");
        assert_eq!(state.refused.as_deref(), Some(LOADING));

        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s2"),
                titled("said long ago".to_owned()),
            )))),
        );
        step(
            &mut state,
            answered(
                Sent::Load(id("s2")),
                AgentResponse::LoadSessionResponse(LoadSessionResponse::new()),
            ),
        );
        let s2 = state
            .open()
            .iter()
            .find(|open| open.id == id("s2"))
            .expect("open");
        assert_eq!(
            s2.info.title,
            MaybeUndefined::Value("said long ago".to_owned()),
            "the replay was lost"
        );
    }

    #[test]
    fn carried_what_the_agent_sends_in_an_open_session_joins_its_info() {
        let mut state = with_s1(&[]);

        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s1"),
                titled("renamed".to_owned()),
            )))),
        );
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("elsewhere"),
                titled("not ours".to_owned()),
            )))),
        );

        assert_eq!(
            state.open()[0].info.title,
            MaybeUndefined::Value("renamed".to_owned())
        );
    }

    #[test]
    fn carried_a_refusal_is_worded_from_its_message_never_its_data() {
        let mut error = Error::new(-32000, "no such session");
        error.data = Some(serde_json::json!({"prompt": "a person's words"}));

        let worded = refusal(&error);

        assert_eq!(worded, "no such session");
        assert!(!worded.contains("person"));
    }

    #[test]
    fn carried_a_refusal_with_no_message_is_worded_by_its_code() {
        assert!(refusal(&Error::new(-32000, "")).contains("-32000"));
    }

    #[test]
    fn carried_a_refused_request_reaches_refused() {
        let mut state = with_s1(&["load"]);

        step(&mut state, Input::Action(Action::Load(id("gone"))));
        step(
            &mut state,
            refused(Sent::Load(id("gone")), "no such session"),
        );

        assert_eq!(state.refused.as_deref(), Some("no such session"));
        assert_eq!(state.out, 0, "the answer came");
    }

    #[test]
    fn capability_each_gated_action_is_refused_unless_ready_says_so() {
        for action in [
            Action::List,
            Action::Load(id("s2")),
            Action::Resume(id("s2")),
            Action::Close(id("s1")),
        ] {
            let mut state = with_s1(&[]);
            let sent = step(&mut state, Input::Action(action.clone()));
            assert!(
                sent.is_empty(),
                "{action:?} was sent to an agent without it"
            );
            assert!(state.refused.is_some(), "{action:?} was refused silently");
        }
    }

    #[test]
    fn capability_each_gated_action_is_sent_when_ready_says_so() {
        let everything = ["list", "load", "resume", "close"];
        for action in [
            Action::List,
            Action::Load(id("s2")),
            Action::Resume(id("s2")),
            Action::Close(id("s1")),
        ] {
            let mut state = with_s1(&everything);
            assert_eq!(
                step(&mut state, Input::Action(action.clone())).len(),
                1,
                "{action:?} was not sent"
            );
            assert_eq!(state.out, 1);
        }
    }

    #[test]
    fn capability_new_is_sent_to_any_ready_agent() {
        let mut state = with_s1(&[]);
        let request = one(step(&mut state, Input::Action(Action::New)));
        assert!(matches!(
            request.request,
            ClientRequest::NewSessionRequest(_)
        ));
    }

    #[test]
    fn addressing_ensure_with_none_current_opens_a_session_and_makes_it_current() {
        let mut state = with_s1(&["close"]);
        step(&mut state, Input::Action(Action::Close(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );

        let request = one(step(&mut state, Input::Ensure));
        let ClientRequest::NewSessionRequest(new) = &request.request else {
            panic!("ensure opens a session: {:?}", request.request);
        };
        assert_eq!(new.cwd, PathBuf::from("/work"));
        step(
            &mut state,
            answered(
                Sent::New,
                AgentResponse::NewSessionResponse(NewSessionResponse::new(id("s2"))),
            ),
        );

        assert_eq!(state.current(), Some(&id("s2")));
    }

    #[test]
    fn addressing_ensure_with_one_current_sends_nothing() {
        let mut state = with_s1(&[]);

        assert!(step(&mut state, Input::Ensure).is_empty());
        assert_eq!(state.current(), Some(&id("s1")));
    }

    #[test]
    fn addressing_ensure_while_a_session_is_opening_sends_nothing_more() {
        let mut state = state();
        step(&mut state, ready(&[]));

        assert!(
            step(&mut state, Input::Ensure).is_empty(),
            "a second session was opened while the first was on its way"
        );
    }

    #[test]
    fn addressing_ensure_before_ready_sends_nothing() {
        let mut state = state();

        assert!(step(&mut state, Input::Ensure).is_empty());
        assert_eq!(state.refused, None, "nobody asked for anything");
    }

    #[test]
    fn addressing_a_refused_ensure_changes_only_refused() {
        let mut state = with_s1(&["close"]);
        step(&mut state, Input::Action(Action::Close(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );
        one(step(&mut state, Input::Ensure));

        step(&mut state, refused(Sent::New, "cannot open one"));

        assert_eq!(state.current(), None);
        assert_eq!(state.refused.as_deref(), Some("cannot open one"));
        assert!(
            !step(&mut state, Input::Ensure).is_empty(),
            "a refused open left ensure thinking one was on its way"
        );
    }

    /// The screen sends `List` on its own each time it opens
    /// (`session-manager/docs/design.md` §1); that must not be what wipes a
    /// refusal the person has not yet had a chance to see. Only the
    /// person's next real action does.
    #[test]
    fn carried_a_refusal_survives_the_screens_own_list_on_open() {
        let mut state = with_s1(&["close", "list"]);
        step(&mut state, Input::Action(Action::Close(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );
        one(step(&mut state, Input::Ensure));
        step(&mut state, refused(Sent::New, "cannot open one"));
        assert_eq!(state.refused.as_deref(), Some("cannot open one"));

        step(&mut state, Input::Action(Action::List));

        assert_eq!(
            state.refused.as_deref(),
            Some("cannot open one"),
            "the screen's own List wiped the refusal before it was seen"
        );
    }

    /// A session's title, what it said and why the agent refused reach no
    /// log: the state names only its shape.
    #[test]
    fn the_agents_words_never_reach_debug() {
        let mut state = with_s1(&["list", "load"]);
        step(&mut state, Input::Action(Action::List));
        step(
            &mut state,
            answered(
                Sent::List,
                AgentResponse::ListSessionsResponse(ListSessionsResponse::new(vec![
                    SessionInfo::new(id("old"), "/work").title("my private title".to_owned()),
                ])),
            ),
        );
        step(&mut state, update("s1", "something private said"));
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("s1"),
                titled("an open session's private title".to_owned()),
            )))),
        );
        step(&mut state, Input::Action(Action::Load(id("gone"))));
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                id("gone"),
                titled("a secret title while still loading".to_owned()),
            )))),
        );
        let mid_load = format!("{state:?}");
        assert!(!mid_load.contains("secret"), "{mid_load}");

        step(
            &mut state,
            refused(Sent::Load(id("gone")), "a private refusal"),
        );

        let shown = format!("{state:?}");
        assert!(!shown.contains("private"), "{shown}");
    }

    #[test]
    fn capability_nothing_is_sent_before_ready() {
        for action in [Action::New, Action::List, Action::Load(id("s2"))] {
            let mut state = state();
            assert!(step(&mut state, Input::Action(action.clone())).is_empty());
            assert!(state.refused.is_some(), "{action:?} was refused silently");
        }
    }

    #[test]
    fn choosing_an_open_session_makes_it_current_and_sends_nothing() {
        let mut state = with_s1(&["resume"]);
        step(&mut state, Input::Action(Action::Resume(id("s2"))));
        step(
            &mut state,
            answered(
                Sent::Resume(id("s2")),
                AgentResponse::ResumeSessionResponse(ResumeSessionResponse::new()),
            ),
        );

        let sent = step(&mut state, Input::Action(Action::Choose(id("s1"))));

        assert!(sent.is_empty());
        assert_eq!(state.current(), Some(&id("s1")));
        assert_eq!(state.out, 0);
    }

    #[test]
    fn choosing_an_open_session_clears_a_previous_refusal() {
        let mut state = with_s1(&[]);
        step(&mut state, Input::Action(Action::Choose(id("never"))));
        assert!(state.refused.is_some(), "the setup did not leave a refusal");

        step(&mut state, Input::Action(Action::Choose(id("s1"))));

        assert_eq!(state.refused, None);
    }

    #[test]
    fn choosing_a_session_not_open_sends_nothing_keeps_the_current_one_and_says_why() {
        let mut state = with_s1(&[]);

        let sent = step(&mut state, Input::Action(Action::Choose(id("never"))));

        assert!(sent.is_empty());
        assert_eq!(state.current(), Some(&id("s1")));
        assert_eq!(state.refused.as_deref(), Some(NOT_OPEN));
    }

    #[test]
    fn choosing_after_the_agent_left_is_refused() {
        let mut state = with_s1(&[]);
        step(&mut state, Input::Event(Event::Left));

        let sent = step(&mut state, Input::Action(Action::Choose(id("s1"))));

        assert!(sent.is_empty());
        assert_eq!(state.current(), None);
        assert_eq!(state.refused.as_deref(), Some(GONE));
    }

    #[test]
    fn a_new_action_clears_the_last_refusal() {
        let mut state = with_s1(&[]);
        step(&mut state, Input::Action(Action::List));
        assert!(state.refused.is_some());

        step(&mut state, Input::Action(Action::New));

        assert_eq!(state.refused, None);
    }

    #[test]
    fn carried_a_request_the_agent_never_answered_is_refused_as_that() {
        let mut state = with_s1(&["load"]);
        step(&mut state, Input::Action(Action::Load(id("s2"))));

        step(
            &mut state,
            Input::Reply(Sent::Load(id("s2")), Reply::Unanswered),
        );

        assert!(state.refused.is_some());
        assert_eq!(state.out, 0);
    }

    fn unopened_refusal(message: &str) -> Unopened {
        Unopened::Refused {
            code: ErrorCode::from(-32000),
            message: message.to_owned(),
        }
    }

    /// With the current session closed: none current, the agent ready.
    fn none_current() -> State {
        let mut state = with_s1(&["close"]);
        step(&mut state, Input::Action(Action::Close(id("s1"))));
        step(
            &mut state,
            answered(
                Sent::Close(id("s1")),
                AgentResponse::CloseSessionResponse(CloseSessionResponse::new()),
            ),
        );
        state
    }

    #[test]
    fn addressing_a_refused_ensure_reports_why_none_opened() {
        let mut state = none_current();
        one(step(&mut state, Input::Ensure));
        assert_eq!(
            settled(&mut state),
            None,
            "reported before the agent answered"
        );

        step(&mut state, refused(Sent::New, "cannot open one"));

        assert_eq!(
            settled(&mut state),
            Some(unopened_refusal("cannot open one"))
        );
        assert_eq!(settled(&mut state), None, "reported twice");
    }

    #[test]
    fn addressing_ensures_made_while_one_waits_share_its_one_report() {
        let mut state = none_current();
        one(step(&mut state, Input::Ensure));
        assert!(
            step(&mut state, Input::Ensure).is_empty(),
            "a second ensure sent a second session/new"
        );

        step(&mut state, refused(Sent::New, "cannot open one"));

        assert_eq!(
            settled(&mut state),
            Some(unopened_refusal("cannot open one"))
        );
        assert_eq!(
            settled(&mut state),
            None,
            "one report per wait, not one per ensure"
        );
    }

    #[test]
    fn addressing_an_ensure_after_the_agent_left_reports_it_gone() {
        let mut state = with_s1(&[]);
        step(&mut state, Input::Event(Event::Left));

        assert!(
            step(&mut state, Input::Ensure).is_empty(),
            "sent to an agent that left"
        );
        assert_eq!(settled(&mut state), Some(Unopened::AgentGone));
    }

    #[test]
    fn addressing_an_ensure_before_ready_waits_and_reports_the_agent_gone_on_left() {
        let mut state = state();
        assert!(step(&mut state, Input::Ensure).is_empty());
        assert_eq!(
            settled(&mut state),
            None,
            "gave up on an agent still starting"
        );

        step(&mut state, Input::Event(Event::Left));

        assert_eq!(settled(&mut state), Some(Unopened::AgentGone));
    }

    #[test]
    fn addressing_an_ensure_before_ready_is_answered_by_the_session_ready_opens() {
        let mut state = state();
        step(&mut state, Input::Ensure);
        step(&mut state, ready(&[]));
        step(
            &mut state,
            answered(
                Sent::New,
                AgentResponse::NewSessionResponse(NewSessionResponse::new(id("s1"))),
            ),
        );

        assert_eq!(
            settled(&mut state),
            None,
            "a session opened, and watch says so"
        );
        assert_eq!(state.current(), Some(&id("s1")));
    }

    #[test]
    fn addressing_an_ensure_made_while_readys_session_is_on_its_way_reports_its_refusal() {
        let mut state = state();
        step(&mut state, ready(&[]));
        assert!(
            step(&mut state, Input::Ensure).is_empty(),
            "a second session/new"
        );

        step(&mut state, refused(Sent::New, "no sessions today"));

        assert_eq!(
            settled(&mut state),
            Some(unopened_refusal("no sessions today"))
        );
    }

    #[test]
    fn addressing_an_ensure_made_while_one_waits_joins_its_wait_and_keeps_its_reason() {
        let mut state = state();
        step(&mut state, ready(&[]));
        assert!(step(&mut state, Input::Ensure).is_empty());
        one(step(&mut state, Input::Action(Action::New)));
        step(&mut state, refused(Sent::New, "first"));
        assert_eq!(settle(&mut state), None, "one session/new is still out");

        assert!(
            step(&mut state, Input::Ensure).is_empty(),
            "a joining ensure sent a session/new"
        );
        assert!(
            state.ensure
                == Ensure::Waiting {
                    why: Some(unopened_refusal("first"))
                },
            "joining the wait forgot why its session/new failed"
        );

        step(&mut state, refused(Sent::New, "second"));

        assert_eq!(
            settle(&mut state),
            Some((1, unopened_refusal("second"))),
            "a joining ensure began a wait of its own"
        );
    }

    #[test]
    fn addressing_an_unreadable_session_new_is_reported_unreadable() {
        let mut state = none_current();
        step(&mut state, Input::Ensure);

        step(
            &mut state,
            Input::Reply(
                Sent::New,
                Reply::Unnamed(srava_agent_link::Raw::new(
                    "session/new",
                    serde_json::json!({}),
                )),
            ),
        );

        assert_eq!(settled(&mut state), Some(Unopened::Unreadable));
    }

    #[test]
    fn addressing_an_ensure_the_agent_never_answered_reports_it_gone() {
        let mut state = none_current();
        step(&mut state, Input::Ensure);

        step(&mut state, Input::Reply(Sent::New, Reply::Unanswered));

        assert_eq!(settled(&mut state), Some(Unopened::AgentGone));
    }

    #[test]
    fn capability_nothing_is_sent_after_the_agent_left() {
        let mut state = with_s1(&["list", "load"]);
        step(&mut state, Input::Event(Event::Left));
        for action in [Action::New, Action::List, Action::Load(id("s2"))] {
            assert!(
                step(&mut state, Input::Action(action.clone())).is_empty(),
                "{action:?} was sent"
            );
            assert!(state.refused.is_some(), "{action:?} was refused silently");
        }
    }

    #[test]
    fn the_agents_words_never_reach_debug_in_why_none_opened() {
        let shown = format!("{:?}", unopened_refusal("a private refusal"));
        assert!(!shown.contains("private"), "{shown}");
        assert!(shown.contains("32000"), "{shown}");
    }
}
