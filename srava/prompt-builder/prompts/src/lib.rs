//! Prompt Builder: builds a prompt from what a person does while holding a
//! chord (`prompt-builder/docs/design.md`).
//!
//! A pure core — `gesture`, `drawing`, `prompt`, `showing` — and one part,
//! `builder`, that holds the state, calls the ports and hands prompts on.
//! It imports ACP's schema and nothing of srava's.

#![forbid(unsafe_code)]

mod builder;
mod contract;
mod drawing;
#[cfg(test)]
mod fixtures;
mod gesture;
pub mod nonempty;
mod prompt;
mod showing;
pub mod space;

pub use builder::{Person, PromptBuilder, World};
pub use contract::*;
pub use prompt::{mark_of, marked};
