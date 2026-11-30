//! One line per tool call, gone with its turn (design §5), at the surface that
//! renders.
//!
//! "A tool call is shown by its `tool_call_id`, updated in place rather than
//! appended again: however many `ToolCall` and `ToolCallUpdate` messages name
//! the same id, the surface that shows replies holds one line for it,
//! carrying its human-readable title, its kind where this build has a
//! rendering for one, and its status. It does not replace, and is not
//! replaced by, a reply streaming at the same time, and it does not outlive
//! the turn that made it, however that turn ended."
//!
//! `view_of` cannot check the "one line, updated in place" half by itself —
//! that bookkeeping lives in `screen::reduce`, checked in `folded.rs` — but it
//! owns the half that decides what a test *can* check without a screen: that
//! the identity survives translation, that a human-readable title is what
//! crosses (never a `Debug` dump), and that an update's absent fields cross as
//! absent rather than as an invented blank.

use agent_client_protocol_schema::v1::{
    SessionUpdate, ToolCall, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use srava_surface::screens::answer::Told;
use srava_surface::screens::answer::event::AgentEvent;
use srava_surface::screens::answer::view::{ToolCallState, View, view_of};

/// The defect this decision exists for: `{:?}` on a `ToolCall` is Rust
/// syntax, not the title the protocol already gives it. Observed live — 33
/// dumps of 7 tool calls buried 40 chunks of an actual reply.
#[test]
fn a_tool_call_is_shown_by_its_title_not_a_debug_dump() {
    let call = ToolCall::new("tc-1", "Read run log tail")
        .kind(ToolKind::Execute)
        .status(ToolCallStatus::InProgress);
    let event = AgentEvent::Named(Box::new(SessionUpdate::ToolCall(call)));

    let View::ToolCall { id, title, .. } = view_of(&Told::FromAgent(None, event)) else {
        panic!("a tool call must draw as a tool call, not fall to the plain wildcard");
    };
    assert_eq!(id, "tc-1");
    let title = title.expect("a `ToolCall`'s title is never optional on the wire");
    assert_eq!(title, "Read run log tail");
    assert!(
        !title.contains("ToolCall") && !title.contains('{'),
        "the protocol's own struct syntax reached a person: {title}"
    );
}

/// The identity a tool line updates by: every message about the same call carries
/// the same id all the way through `view_of`, whether it is the initial
/// `ToolCall` or a later `ToolCallUpdate`.
#[test]
fn the_initial_call_and_its_updates_share_one_id() {
    let opened = AgentEvent::Named(Box::new(SessionUpdate::ToolCall(ToolCall::new(
        "tc-1",
        "Read run log tail",
    ))));
    let progressed = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(
        ToolCallUpdate::new(
            "tc-1",
            ToolCallUpdateFields::new().status(ToolCallStatus::InProgress),
        ),
    )));
    let finished = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(
        ToolCallUpdate::new(
            "tc-1",
            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
        ),
    )));

    let ids: Vec<String> = [opened, progressed, finished]
        .into_iter()
        .map(|event| {
            let View::ToolCall { id, .. } = view_of(&Told::FromAgent(None, event)) else {
                panic!("every one of these must draw as a tool call");
            };
            id
        })
        .collect();

    assert_eq!(
        ids,
        vec!["tc-1", "tc-1", "tc-1"],
        "a call and every update to it must carry the same id, \
         which is the only thing that lets the answer card update one line"
    );
}

/// A `ToolCallUpdate`'s fields are each independently optional — absent
/// means "unchanged" — and `view_of` has no table of calls seen before to
/// resolve that against. It must carry `None`, never a guessed or blank
/// value, so that only the answer card — which does keep that state — decides
/// what "unchanged" means for what it already drew.
#[test]
fn an_update_naming_no_title_carries_none_not_a_blank() {
    let update = ToolCallUpdate::new(
        "tc-1",
        ToolCallUpdateFields::new().status(ToolCallStatus::Failed),
    );
    let event = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(update)));

    let View::ToolCall {
        title,
        kind,
        status,
        ..
    } = view_of(&Told::FromAgent(None, event))
    else {
        panic!("a tool call update must draw as a tool call");
    };
    assert_eq!(
        title, None,
        "an unset title must not become an empty string"
    );
    assert_eq!(
        kind, None,
        "an unset kind must not become a guessed default"
    );
    assert_eq!(status, Some(ToolCallState::Failed));
}

/// A failed call must read differently from a completed one — the wire and
/// the answer card are what actually draw the difference, but the status this
/// carries is what they draw it from, so a status silently collapsed to one
/// value here would make that impossible downstream.
#[test]
fn a_failed_status_is_distinct_from_a_completed_one() {
    let failed = ToolCall::new("tc-1", "Run the build").status(ToolCallStatus::Failed);
    let completed = ToolCall::new("tc-2", "Run the tests").status(ToolCallStatus::Completed);

    let View::ToolCall {
        status: failed_status,
        ..
    } = view_of(&Told::FromAgent(
        None,
        AgentEvent::Named(Box::new(SessionUpdate::ToolCall(failed))),
    ))
    else {
        panic!("a tool call must draw as a tool call");
    };
    let View::ToolCall {
        status: completed_status,
        ..
    } = view_of(&Told::FromAgent(
        None,
        AgentEvent::Named(Box::new(SessionUpdate::ToolCall(completed))),
    ))
    else {
        panic!("a tool call must draw as a tool call");
    };

    assert_ne!(failed_status, completed_status);
    assert_eq!(failed_status, Some(ToolCallState::Failed));
    assert_eq!(completed_status, Some(ToolCallState::Completed));
}
