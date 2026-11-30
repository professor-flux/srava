//! Each setting Launcher applies live, against the fakes: a chord swapped
//! for another, sounds muted, the sessions counted, and the agent replaced
//! with none of the old one's events or questions left behind.

use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol_schema::ProtocolVersion;
use agent_client_protocol_schema::v1::{
    ContentBlock, InitializeResponse, PermissionOption, PermissionOptionKind, ToolCallUpdate,
    ToolCallUpdateFields,
};
use srava_agent_link::{AgentLink, Event, RequestId, RequestPermissionRequest, SessionId};
use srava_connect::{Counted, Live, Mute, Rechord, Template};
use srava_fakes::{Recorder, chord::Chord as FakeChord, link::Link, prompts::Prompts};
use srava_prompt_builder::{Chord, Emit, Moment, Press, Sounds};
use srava_session_manager::{Open, Panel, SessionUpdate, SessionsScreen};
use srava_turn_view::{Question, QuestionScreen, Turn, TurnScreen};

fn listening() -> (Emit<Press>, Recorder<Press>) {
    let heard = Recorder::<Press>::new();
    let record = heard.clone();
    (Arc::new(move |press| record.record(press)), heard)
}

#[test]
fn a_new_chord_replaces_the_old_without_restart() {
    let a = Arc::new(FakeChord::new());
    let b = Arc::new(FakeChord::new());
    let rechord = Rechord::new(Arc::clone(&a) as Arc<dyn Chord>);
    let (emit, heard) = listening();
    rechord.start(emit);
    assert_eq!((a.starts(), a.stops()), (1, 0));

    rechord.replace(Arc::clone(&b) as Arc<dyn Chord>);

    assert_eq!((a.stops(), b.starts()), (1, 1), "a was not swapped for b");
    b.press(Press::Up);
    assert_eq!(heard.seen(), vec![Press::Up], "b's press did not arrive");
    a.press(Press::Cancel);
    assert_eq!(
        heard.seen(),
        vec![Press::Up],
        "a press from the stopped chord arrived"
    );
}

#[test]
fn a_second_replace_stops_the_first_replacement() {
    let a = Arc::new(FakeChord::new());
    let b = Arc::new(FakeChord::new());
    let c = Arc::new(FakeChord::new());
    let rechord = Rechord::new(Arc::clone(&a) as Arc<dyn Chord>);
    let (emit, heard) = listening();
    rechord.start(emit);

    rechord.replace(Arc::clone(&b) as Arc<dyn Chord>);
    rechord.replace(Arc::clone(&c) as Arc<dyn Chord>);

    assert_eq!(a.stops(), 1);
    assert_eq!((b.starts(), b.stops()), (1, 1), "b was left running");
    assert_eq!((c.starts(), c.stops()), (1, 0));
    b.press(Press::Cancel);
    c.press(Press::Up);
    assert_eq!(heard.seen(), vec![Press::Up], "only c may be heard");
}

#[test]
fn a_chord_replaced_before_it_started_is_started_only_once_it_is() {
    let a = Arc::new(FakeChord::new());
    let b = Arc::new(FakeChord::new());
    let rechord = Rechord::new(Arc::clone(&a) as Arc<dyn Chord>);

    rechord.replace(Arc::clone(&b) as Arc<dyn Chord>);
    assert_eq!((a.starts(), a.stops(), b.starts()), (0, 1, 0));

    let (emit, heard) = listening();
    rechord.start(emit);
    assert_eq!(b.starts(), 1);
    b.press(Press::Up);
    assert_eq!(heard.seen(), vec![Press::Up]);
}

#[test]
fn a_muted_sound_plays_nothing_and_unmuting_restores_it() {
    let played = Recorder::<Moment>::new();
    let mute = Mute::new(Arc::new(played.clone()) as Arc<dyn Sounds>, true);

    mute.play(Moment::Armed);
    mute.set(false);
    mute.play(Moment::Sealed);
    assert_eq!(played.seen(), vec![Moment::Armed], "a muted sound played");
    assert!(!mute.is_on());

    mute.set(true);
    mute.play(Moment::Sealed);
    assert_eq!(played.seen(), vec![Moment::Armed, Moment::Sealed]);
    assert!(mute.is_on());
}

#[test]
fn the_count_is_the_open_sessions_last_shown() {
    let inner = Recorder::<Panel>::new();
    let counted = Counted::new(Arc::new(inner.clone()) as Arc<dyn SessionsScreen>);
    assert_eq!(counted.open(), 0, "nothing was shown yet");

    let open = |id: &str| Open {
        id: SessionId::new(id.to_owned()),
        info: srava_session_manager::SessionInfoUpdate::new(),
        replay: Arc::<[SessionUpdate]>::from(Vec::new()),
    };
    let panel = |sessions: Vec<Open>| Panel {
        listing: srava_session_manager::Listing::Unasked,
        open: sessions,
        current: None,
        loading: Vec::new(),
        asking: false,
        refused: None,
    };
    counted.show(panel(vec![open("s1"), open("s2")]));
    assert_eq!(counted.open(), 2);
    assert_eq!(inner.len(), 1, "the panel did not reach the screen");

    counted.show(panel(vec![open("s1")]));
    assert_eq!(counted.open(), 1, "the count is not the last panel's");
    assert_eq!(inner.len(), 2);
}

/// A live over recorders, with a folder chosen and nothing wired yet.
struct Room {
    live: Live,
    prompts: Arc<Prompts>,
    questions: Recorder<Vec<Question>>,
}

fn room() -> Room {
    let prompts = Arc::new(Prompts::new());
    let questions = Recorder::<Vec<Question>>::new();
    let live = Live::new(Template {
        directory: PathBuf::from("/work"),
        sessions: Arc::new(Recorder::<Panel>::new()) as Arc<dyn SessionsScreen>,
        cards: Arc::new(Recorder::<Vec<Turn>>::new()) as Arc<dyn TurnScreen>,
        questions: Arc::new(questions.clone()) as Arc<dyn QuestionScreen>,
        prompts: Arc::clone(&prompts) as Arc<dyn srava_prompt_builder::Prompts>,
    });
    Room {
        live,
        prompts,
        questions,
    }
}

fn ready() -> Event {
    Event::Ready(Box::new(InitializeResponse::new(ProtocolVersion::V1)))
}

fn opened(requests: &[String]) -> usize {
    requests.iter().filter(|m| *m == "session/new").count()
}

#[test]
fn replacing_the_agent_routes_events_only_from_the_new_link() {
    let room = room();
    let link1 = Arc::new(Link::new());
    let link2 = Arc::new(Link::new());

    room.live.replace(Arc::clone(&link1) as Arc<dyn AgentLink>);
    link1.report(ready());
    assert_eq!(opened(&link1.requests()), 1, "the first link was not heard");

    room.live.replace(Arc::clone(&link2) as Arc<dyn AgentLink>);
    link1.report(ready());
    assert_eq!(
        opened(&link1.requests()),
        1,
        "the replaced link still reaches the components"
    );
    link2.report(ready());
    assert_eq!(opened(&link2.requests()), 1, "the new link was not heard");
}

#[test]
fn replacing_the_agent_withdraws_the_old_agents_questions() {
    let room = room();
    let link1 = Arc::new(Link::new());
    let link2 = Arc::new(Link::new());
    room.live.replace(Arc::clone(&link1) as Arc<dyn AgentLink>);
    link1.report(ready());
    link1.opens("s1");
    room.prompts.build(vec![ContentBlock::from("hello")]);
    link1.report(Event::Asked(
        RequestId::Number(1),
        Box::new(RequestPermissionRequest::new(
            SessionId::new("s1"),
            ToolCallUpdate::new("tc", ToolCallUpdateFields::new()),
            vec![
                PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
                PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
            ],
        )),
    ));
    assert_eq!(
        room.questions.seen().last().map(Vec::len),
        Some(1),
        "the question was never shown"
    );

    link1.report(Event::Left);
    room.live.replace(Arc::clone(&link2) as Arc<dyn AgentLink>);

    assert_eq!(
        room.questions.seen().last().map(Vec::len),
        Some(0),
        "the old agent's question is still up"
    );
    // Whatever the old agent still says reaches nobody: not the screen,
    // and no answer goes back to it.
    link1.report(Event::Asked(
        RequestId::Number(2),
        Box::new(RequestPermissionRequest::new(
            SessionId::new("s1"),
            ToolCallUpdate::new("tc2", ToolCallUpdateFields::new()),
            vec![PermissionOption::new(
                "reject",
                "Reject",
                PermissionOptionKind::RejectOnce,
            )],
        )),
    ));
    assert_eq!(room.questions.seen().last().map(Vec::len), Some(0));
    assert!(
        link1.answered().is_empty(),
        "the old agent was still served"
    );
    assert!(
        link2.answered().is_empty(),
        "the new agent was answered for it"
    );
    assert!(
        link2.requests().is_empty(),
        "the new agent was sent something"
    );
}

#[test]
fn a_new_session_after_a_folder_change_opens_there() {
    let room = room();
    let link = Arc::new(Link::new());
    room.live.replace(Arc::clone(&link) as Arc<dyn AgentLink>);

    room.live.directory(PathBuf::from("/two"));
    link.report(ready());

    assert_eq!(link.opened_in(), vec![PathBuf::from("/two")]);
}

#[test]
fn a_replaced_agent_opens_sessions_in_the_folder_chosen_before_it() {
    let room = room();
    let link1 = Arc::new(Link::new());
    let link2 = Arc::new(Link::new());
    room.live.replace(Arc::clone(&link1) as Arc<dyn AgentLink>);
    room.live.directory(PathBuf::from("/two"));

    room.live.replace(Arc::clone(&link2) as Arc<dyn AgentLink>);
    link2.report(ready());

    assert_eq!(link2.opened_in(), vec![PathBuf::from("/two")]);
}

/// A chord that, while it stops, has the `Rechord` it sits in replaced once
/// more: a second replace arriving in the middle of the first.
struct ReplacesWhileStopping {
    rechord: std::sync::Mutex<Option<Arc<Rechord>>>,
    then: Arc<dyn Chord>,
}

impl Chord for ReplacesWhileStopping {
    fn start(&self, _: Emit<Press>) {}
    fn stop(&self) {
        let rechord = self
            .rechord
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(rechord) = rechord {
            rechord.replace(Arc::clone(&self.then));
        }
    }
}

#[test]
fn a_replace_made_while_another_is_stopping_its_chord_leaves_only_the_last_chord_running() {
    let b = Arc::new(FakeChord::new());
    let c = Arc::new(FakeChord::new());
    let a = Arc::new(ReplacesWhileStopping {
        rechord: std::sync::Mutex::new(None),
        then: Arc::clone(&c) as Arc<dyn Chord>,
    });
    let rechord = Rechord::new(Arc::clone(&a) as Arc<dyn Chord>);
    *a.rechord
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::clone(&rechord));
    let (emit, heard) = listening();
    rechord.start(emit);

    // a is stopped by this replace, and stopping it replaces b with c.
    rechord.replace(Arc::clone(&b) as Arc<dyn Chord>);

    assert_eq!(b.starts(), 0, "b was started after c had replaced it");
    assert_eq!((c.starts(), c.stops()), (1, 0));
    c.press(Press::Up);
    assert_eq!(heard.seen(), vec![Press::Up], "only c may be heard");
}
