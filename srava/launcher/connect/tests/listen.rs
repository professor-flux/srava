//! Agent Link takes one listener; Launcher starts it once and hands every
//! event to both Session Manager and Turn View.

use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol_schema::ProtocolVersion;
use agent_client_protocol_schema::v1::{ContentBlock, InitializeResponse};
use srava_agent_link::{AgentLink, Event, SessionId};
use srava_connect::{Addresser, listen};
use srava_fakes::{Recorder, link::Link, prompts::Prompts};
use srava_session_manager::{ChosenSession, Panel, SessionManager};
use srava_turn_view::{
    Failure, Question, QuestionScreen, Turn, TurnScreen, TurnState, TurnView, Turns as _, Unopened,
};

#[test]
fn every_event_reaches_session_manager_and_turn_view() {
    let link = Arc::new(Link::new());
    let sessions = SessionManager::new(
        Arc::clone(&link) as Arc<dyn AgentLink>,
        Arc::new(Recorder::<Panel>::new()),
        PathBuf::from("/work"),
    );
    let cards = Arc::new(Recorder::<Vec<Turn>>::new());
    let questions = Arc::new(Recorder::<Vec<Question>>::new());
    let turns = TurnView::new(
        Arc::clone(&link) as Arc<dyn AgentLink>,
        Arc::clone(&cards) as Arc<dyn TurnScreen>,
        Arc::clone(&questions) as Arc<dyn QuestionScreen>,
    );
    turns.prompt(SessionId::new("s1"), vec![ContentBlock::from("hi")]);

    listen(&*link, &sessions, &turns);
    link.report(Event::Ready(Box::new(InitializeResponse::new(
        ProtocolVersion::V1,
    ))));
    link.report(Event::Left);

    assert!(
        link.requests().contains(&"session/new".to_owned()),
        "Session Manager did not hear Ready"
    );
    let last = cards.seen().last().cloned().expect("a card");
    assert_eq!(
        last[0].state,
        TurnState::AgentGone,
        "Turn View did not hear Left"
    );
}

/// A prompt made while the agent is still starting, and the agent then
/// never starts: the link's `Left` reaches Session Manager first, whose
/// report hands the prompt to Turn View unsent, and then Turn View hears
/// the same `Left`. The prompt is still shown failed with why.
#[test]
fn addressing_a_prompt_no_session_took_stays_failed_when_turn_view_hears_left() {
    let link = Arc::new(Link::new());
    let sessions = SessionManager::new(
        Arc::clone(&link) as Arc<dyn AgentLink>,
        Arc::new(Recorder::<Panel>::new()),
        PathBuf::from("/work"),
    );
    let cards = Arc::new(Recorder::<Vec<Turn>>::new());
    let questions = Arc::new(Recorder::<Vec<Question>>::new());
    let turns = TurnView::new(
        Arc::clone(&link) as Arc<dyn AgentLink>,
        Arc::clone(&cards) as Arc<dyn TurnScreen>,
        Arc::clone(&questions) as Arc<dyn QuestionScreen>,
    );
    let prompts = Arc::new(Prompts::new());
    let _addresser = Addresser::connect(
        &*prompts,
        Arc::clone(&sessions) as Arc<dyn ChosenSession>,
        Arc::clone(&turns) as Arc<dyn srava_turn_view::Turns>,
    );
    listen(&*link, &sessions, &turns);
    prompts.build(vec![ContentBlock::from("anyone there")]);

    link.report(Event::Left);

    let last = cards.seen().last().cloned().expect("a card");
    let shown: Vec<_> = last.iter().map(|turn| turn.state.clone()).collect();
    assert_eq!(
        shown,
        vec![TurnState::Failed(Failure::Unopened(Unopened::AgentGone))]
    );
}
