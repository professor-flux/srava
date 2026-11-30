//! A surface's state is decided where it can be checked.
//!
//! What the answer card shows after a sequence of events is a function of that
//! sequence alone, computed with no screen present. These are the rules that
//! spanned two events and therefore could not live in `view_of`: before
//! `screen.rs` they lived in the page's JavaScript, where nothing in this
//! repository could reach them.

use agent_client_protocol_schema::v1::{
    ContentChunk, MessageId, SessionUpdate, ToolCall, ToolCallStatus, ToolCallUpdate,
    ToolCallUpdateFields, ToolKind,
};
use srava_surface::screens::answer::ReplyId;
use srava_surface::screens::answer::Told;
use srava_surface::screens::answer::event::AgentEvent;
use srava_surface::screens::answer::markdown::Block;
use srava_surface::screens::answer::screen::{Face, Screen, reduce};
use srava_surface::screens::answer::view::{ToolCallKind, ToolCallState};

fn chunk(id: &str, text: &str) -> Told {
    let mut c = ContentChunk::new(text.into());
    c.message_id = Some(MessageId::new(id));
    Told::FromAgent(
        None,
        AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(c))),
    )
}

fn shown(update: SessionUpdate) -> Told {
    Told::FromAgent(None, AgentEvent::Named(Box::new(update)))
}

/// A prompt id, sealed from a gesture the way `carried_whole_reply.rs` obtains one. A
/// `Prompt` is constructible only from a `Snapshot` that already exists,
/// and a test-only constructor would weaken that where nobody looks.
fn finished() -> ReplyId {
    ReplyId::new(1)
}

/// A whole session, folded in one pass: a question answered, a reply that
/// streams while a tool runs, and a turn that ends. What is on the card at
/// the end is a function of that sequence and nothing else.
#[test]
fn a_whole_session_folds_to_one_screen() {
    let mut screen = Screen::default();

    reduce(&mut screen, &chunk("m1", "Looking at "));
    reduce(
        &mut screen,
        &shown(SessionUpdate::ToolCall(
            ToolCall::new("tc-1", "Read panel.js")
                .kind(ToolKind::Read)
                .status(ToolCallStatus::InProgress),
        )),
    );
    reduce(
        &mut screen,
        &shown(SessionUpdate::ToolCall(
            ToolCall::new("tc-2", "Grep screen.rs")
                .kind(ToolKind::Search)
                .status(ToolCallStatus::InProgress),
        )),
    );
    reduce(&mut screen, &chunk("m1", "the panel.\n\n- one\n- two"));
    reduce(
        &mut screen,
        &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "tc-1",
            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
        ))),
    );
    reduce(
        &mut screen,
        &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "tc-2",
            ToolCallUpdateFields::new().status(ToolCallStatus::Failed),
        ))),
    );
    reduce(&mut screen, &chunk("m1", " Done."));

    // Mid-turn: the reply accumulated whole, two tool lines, each edited in
    // place rather than appended again.
    let Face::Streaming { text, .. } = &screen.face else {
        panic!("the reply must still be streaming");
    };
    assert_eq!(text, "Looking at the panel.\n\n- one\n- two Done.");
    assert_eq!(screen.working(), None, "the reply streams, so no word");
    assert_eq!(screen.tools.len(), 2);
    assert_eq!(screen.tools[0].title, "Read panel.js");
    assert_eq!(screen.tools[0].kind, Some(ToolCallKind::Read));
    assert_eq!(screen.tools[0].status, ToolCallState::Completed);
    assert_eq!(screen.tools[1].title, "Grep screen.rs");
    assert_eq!(screen.tools[1].kind, Some(ToolCallKind::Search));
    assert_eq!(screen.tools[1].status, ToolCallState::Failed);

    reduce(&mut screen, &Told::TurnFinished(finished()));

    // The turn ended: parsed once, whole, and its tools ended with it.
    let Face::Finished { blocks } = &screen.face else {
        panic!("a finished turn draws as finished");
    };
    assert!(
        blocks.iter().any(|b| matches!(b, Block::List { .. })),
        "the whole reply was parsed, including what arrived last"
    );
    assert!(screen.tools.is_empty(), "a turn's tools end with the turn");
    assert_eq!(screen.working(), None, "and so does its word");

    // A second turn starts clean: no tool line from the first turn survives
    // into it.
    reduce(
        &mut screen,
        &shown(SessionUpdate::ToolCall(
            ToolCall::new("tc-3", "Run the tests").status(ToolCallStatus::InProgress),
        )),
    );
    assert_eq!(screen.tools.len(), 1);
    assert_eq!(screen.tools[0].id, "tc-3");
    assert_eq!(screen.working(), Some("Working"), "a call of no kind");
}

/// Restated at the surface: nothing from an abandoned turn appears in
/// the next one.
#[test]
fn an_abandoned_reply_reaches_no_later_prompt() {
    let mut screen = Screen::default();
    reduce(&mut screen, &chunk("m1", "abandoned text"));
    reduce(&mut screen, &Told::Abandoned(finished()));
    reduce(&mut screen, &chunk("m2", "the next reply"));
    reduce(&mut screen, &Told::TurnFinished(finished()));

    let Face::Finished { blocks } = &screen.face else {
        panic!("the second turn must finish");
    };
    let all: String = blocks
        .iter()
        .map(|b| match b {
            Block::Para(t) | Block::Heading(t) | Block::Code(t) | Block::Note(t) => t.clone(),
            Block::List { items, .. } => items.join(" "),
            Block::Table { header, rows } => header
                .iter()
                .chain(rows.iter().flatten())
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect();
    assert!(
        !all.contains("abandoned"),
        "abandoned text reached a later prompt"
    );
    assert!(all.contains("the next reply"));
}
