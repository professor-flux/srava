//! `wire` against the fakes: the parts it is given are connected, so a
//! prompt reaches Session Manager and what the link reports reaches both
//! components.

use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol_schema::v1::ContentBlock;
use srava_agent_link::{AgentLink, Event};
use srava_connect::{Parts, wire};
use srava_fakes::{Recorder, link::Link, prompts::Prompts};
use srava_session_manager::{Panel, SessionsScreen};
use srava_turn_view::{Failure, Question, QuestionScreen, Turn, TurnScreen, TurnState, Unopened};

/// A prompt made while the agent starts, and the agent then leaves: only a
/// prompt that reached the Addresser, and a `Left` that reached Session
/// Manager and Turn View, end as a failed card.
#[test]
fn addressing_through_wire_a_prompt_no_session_took_is_shown_failed_when_the_agent_leaves() {
    let link = Arc::new(Link::new());
    let prompts = Arc::new(Prompts::new());
    let cards = Recorder::<Vec<Turn>>::new();
    let _wired = wire(Parts {
        link: Arc::clone(&link) as Arc<dyn AgentLink>,
        directory: PathBuf::from("/work"),
        sessions: Arc::new(Recorder::<Panel>::new()) as Arc<dyn SessionsScreen>,
        cards: Arc::new(cards.clone()) as Arc<dyn TurnScreen>,
        questions: Arc::new(Recorder::<Vec<Question>>::new()) as Arc<dyn QuestionScreen>,
        prompts: Arc::clone(&prompts) as Arc<dyn srava_prompt_builder::Prompts>,
    });

    prompts.build(vec![ContentBlock::from("anyone there")]);
    link.report(Event::Left);

    let last = cards.seen().last().cloned().expect("a card");
    let shown: Vec<_> = last.iter().map(|turn| turn.state.clone()).collect();
    assert_eq!(
        shown,
        vec![TurnState::Failed(Failure::Unopened(Unopened::AgentGone))]
    );
}
