//! Session Manager: the sessions srava holds open with the agent, and which
//! of them is current (`session-manager/docs/design.md`).
//!
//! A pure core — `state`, `step`, `panel` — and one part, `manager`, that
//! holds the state, sends through Agent Link, and reports. It uses Agent
//! Link and nothing else.

#![forbid(unsafe_code)]

mod contract;
mod manager;
mod panel;
mod state;
mod step;

pub use contract::{
    Action, ChosenSession, Emit, ErrorCode, Listing, Open, Panel, SessionId, SessionInfo,
    SessionInfoUpdate, SessionUpdate, SessionsScreen, Unopened,
};
pub use manager::SessionManager;
