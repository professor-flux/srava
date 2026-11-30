//! Turn View: runs each turn in its session, shows it, and puts the agent's
//! questions to a person (`turn-view/docs/design.md`).
//!
//! A pure core — `state`, `step`, `showing` — and one part,
//! `turns`, that holds the state, sends through Agent Link, and shows. It
//! uses Agent Link and nothing else.

#![forbid(unsafe_code)]

mod contract;
mod showing;
mod state;
mod step;
mod turns;

pub use contract::{
    Action, ContentBlock, Emit, ErrorCode, Failure, Log, PermissionOptionId, Question,
    QuestionScreen, Raw, RequestId, RequestPermissionRequest, Said, SessionId, SessionUpdate,
    StopReason, Turn, TurnId, TurnScreen, TurnState, Turns, Unopened,
};
pub use turns::TurnView;
