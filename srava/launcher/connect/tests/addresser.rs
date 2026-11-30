//! The Addresser against substitutes of the three contracts it connects:
//! Prompt Builder's prompts, Session Manager's current session, and Turn
//! View's turns (`launcher/docs/design.md` §2, Addressing).

use std::sync::Arc;

use srava_connect::Addresser;
use srava_fakes::chosen::Chosen;
use srava_fakes::prompts::Prompts as Built;
use srava_fakes::turns::Turns;
use srava_prompt_builder::ContentBlock;
use srava_session_manager::{ChosenSession, SessionId};

struct World {
    built: Arc<Built>,
    chosen: Arc<Chosen>,
    turns: Arc<Turns>,
    _addresser: Arc<Addresser>,
}

fn world() -> World {
    let built = Arc::new(Built::default());
    let chosen = Arc::new(Chosen::new());
    let turns = Arc::new(Turns::new());
    let addresser = Addresser::connect(
        &*built,
        Arc::clone(&chosen) as Arc<dyn ChosenSession>,
        Arc::clone(&turns) as Arc<dyn srava_turn_view::Turns>,
    );
    World {
        built,
        chosen,
        turns,
        _addresser: addresser,
    }
}

fn s(id: &str) -> SessionId {
    SessionId::new(id)
}

#[test]
fn addressing_a_prompt_goes_to_the_session_current_when_it_is_handed_on() {
    let w = world();
    w.chosen.choose(Some("s1"));
    w.built.build(vec![ContentBlock::from("first")]);
    w.chosen.choose(Some("s2"));
    w.built.build(vec![ContentBlock::from("second")]);
    assert_eq!(w.turns.sessions(), [s("s1"), s("s2")]);
}

/// A message written in a conversation goes to that conversation's
/// session, even when the current session moved before it arrived.
#[test]
fn addressing_a_message_goes_to_the_session_it_was_written_in_whichever_is_current() {
    let w = world();
    w.chosen.choose(Some("s1"));
    w.built
        .write(s("s2"), vec![ContentBlock::from("and then?")]);
    w.built.build(vec![ContentBlock::from("a chord's")]);
    assert_eq!(w.turns.sessions(), [s("s2"), s("s1")]);
    assert_eq!(w.chosen.ensured(), 0);
}

#[test]
fn addressing_with_none_current_ensure_is_called_and_the_prompt_goes_to_the_session_it_opens() {
    let w = world();
    w.built.build(vec![ContentBlock::from("anyone there")]);
    assert_eq!(w.chosen.ensured(), 1);
    assert!(
        w.turns.prompts().is_empty(),
        "sent before a session was current"
    );
    w.chosen.choose(Some("s1"));
    assert_eq!(w.turns.sessions(), [s("s1")]);
}

#[test]
fn addressing_a_later_prompt_replaces_the_one_waiting() {
    let w = world();
    w.built.build(vec![ContentBlock::from("first")]);
    w.built.build(vec![ContentBlock::from("second")]);
    w.chosen.choose(Some("s1"));
    assert_eq!(w.turns.prompts(), [vec![ContentBlock::from("second")]]);
}

#[test]
fn addressing_a_session_reported_from_inside_ensure_takes_the_waiting_prompt() {
    let w = world();
    w.chosen.opens_on_ensure("s1");
    w.built.build(vec![ContentBlock::from("hi")]);
    assert_eq!(w.turns.sessions(), [s("s1")]);
}

/// A `Turns` whose `prompt` makes Prompt Builder hand on the next prompt, as
/// a listener may: the second reaches Turn View after the first.
#[test]
fn addressing_what_is_handed_on_from_inside_a_delivery_follows_it() {
    let w = world();
    w.chosen.choose(Some("s1"));
    let built = Arc::clone(&w.built);
    w.turns.on_prompt(move |n| {
        if n == 1 {
            built.build(vec![ContentBlock::from("second")]);
        }
    });
    w.built.build(vec![ContentBlock::from("first")]);
    assert_eq!(
        w.turns.prompts(),
        [
            vec![ContentBlock::from("first")],
            vec![ContentBlock::from("second")]
        ]
    );
}

#[test]
fn addressing_a_waiting_prompt_is_handed_on_unsent_when_no_session_can_be_opened() {
    let w = world();
    w.built.build(vec![ContentBlock::from("anyone there")]);

    w.chosen
        .cannot_open(srava_session_manager::Unopened::AgentGone);

    assert_eq!(
        w.turns.unsent(),
        vec![(
            vec![ContentBlock::from("anyone there")],
            srava_turn_view::Unopened::AgentGone
        )]
    );
    assert!(w.turns.prompts().is_empty(), "sent without a session");
}

#[test]
fn addressing_after_a_prompt_fails_unsent_the_next_prompt_ensures_again() {
    let w = world();
    w.built.build(vec![ContentBlock::from("first")]);
    w.chosen
        .cannot_open(srava_session_manager::Unopened::AgentGone);

    w.built.build(vec![ContentBlock::from("second")]);

    assert_eq!(w.chosen.ensured(), 2);
    assert_eq!(
        w.turns.unsent().len(),
        1,
        "the second failed before it was refused"
    );
}

#[test]
fn addressing_no_session_opened_with_nothing_waiting_hands_nothing_on() {
    let w = world();
    w.chosen.choose(Some("s1"));

    w.chosen
        .cannot_open(srava_session_manager::Unopened::AgentGone);
    w.built.build(vec![ContentBlock::from("hi")]);

    assert!(w.turns.unsent().is_empty());
    assert_eq!(w.turns.sessions(), [s("s1")]);
}
