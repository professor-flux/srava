//! `carried` (design §2, "Nothing is lost"), at the surface that renders.
//!
//! "A reply that finished is parsed once, as a whole, and every part of it
//! reaches the surface that shows replies. A reply whose turn did not finish
//! is shown plainly, and no part of it appears in another prompt's reply —
//! including whatever the agent goes on sending between a supersession and
//! the moment it stops."
//!
//! The second clause is the one a surface can break on its own: a card that
//! parsed as chunks arrived would show a half-written list as some other
//! shape, and a reply whose turn never ended would never be drawn at all.

use agent_client_protocol_schema::v1::{ContentChunk, SessionUpdate};
use srava_surface::screens::answer::ReplyId;
use srava_surface::screens::answer::Told;
use srava_surface::screens::answer::event::AgentEvent;
use srava_surface::screens::answer::markdown::{Block, parse};
use srava_surface::screens::answer::view::{View, view_of};

/// A message in a shape this build of the schema names. The answer card's own
/// fixture, `screens::answer::event::fixtures::named`, is test-only inside the crate
/// and so out of this test's reach.
fn named() -> AgentEvent {
    AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(
        ContentChunk::new("here is what I found".into()),
    )))
}

#[test]
fn carried_a_finished_turn_draws_a_finished_view() {
    // Sealed from a gesture, the way `carried_bookkeeping.rs` obtains one. A
    // `Prompt` is constructible only from a `Snapshot` that already exists,
    // and a test-only constructor would weaken that where nobody looks.
    let id = ReplyId::new(1);

    assert!(
        matches!(view_of(&Told::TurnFinished(id)), View::Finished { .. }),
        "a finished turn must have a view of its own"
    );
}

#[test]
fn carried_a_view_kind_with_no_arm_is_still_never_nothing() {
    let id = ReplyId::new(1);

    assert_ne!(
        view_of(&Told::TurnFinished(id)),
        View::Nothing,
        "a finished turn drawn as nothing is a drop"
    );
}

/// The half of the rule above that `view_of` alone cannot prove: that a reply parsed as a
/// whole loses no part of itself. `view_of` carries no memory of prior chunks
/// (`TurnFinished` names only the prompt), so the answer card is the one
/// that accumulates text and parses it once the turn ends. This test exercises
/// that same parse — on a reply built from every shape the grammar recognises —
/// and checks that each block survives, in order, intact.
#[test]
fn carried_a_multi_block_reply_is_parsed_once_with_every_part_intact() {
    let reply = "\
# Findings

Here is the paragraph that explains it.

- first item
- second item

```
fn example() {}
```

> NOTE: a note worth keeping
";

    let blocks = parse(reply);

    assert_eq!(
        blocks,
        vec![
            Block::Heading("Findings".to_owned()),
            Block::Para("Here is the paragraph that explains it.".to_owned()),
            Block::List {
                ordered: false,
                items: vec!["first item".to_owned(), "second item".to_owned()],
            },
            Block::Code("fn example() {}".to_owned()),
            Block::Note("a note worth keeping".to_owned()),
        ],
        "every block of the reply must survive the parse, in order, with none lost or merged"
    );
}

/// The second sentence of the rule above: a reply whose turn did not finish is shown
/// plainly. While it is still streaming it draws as `View::Streaming`,
/// and a turn that ends without finishing cleanly — superseded, or the agent
/// gone — still draws as unstructured text. Structure appears only at
/// a clean finish; none of these three ever draws as `View::Finished`.
#[test]
fn carried_a_turn_that_did_not_finish_is_shown_plainly() {
    let id = ReplyId::new(1);

    let still_streaming = view_of(&Told::FromAgent(Some(id), named()));
    assert!(
        matches!(still_streaming, View::Streaming { .. }),
        "a reply still being written must draw as streaming, plain text: {still_streaming:?}"
    );

    let superseded = view_of(&Told::Superseded(id));
    assert!(
        !matches!(superseded, View::Finished { .. }),
        "a superseded turn has no finished reply to parse: {superseded:?}"
    );

    let agent_gone = view_of(&Told::AgentGone);
    assert!(
        !matches!(agent_gone, View::Finished { .. }),
        "an agent that left partway through has no finished reply to parse: {agent_gone:?}"
    );
}
