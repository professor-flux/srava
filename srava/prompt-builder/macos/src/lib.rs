//! macOS: Prompt Builder's platform part — the chord, the pointer, the
//! capture, the sounds and the grants, behind its ports
//! (`prompt-builder/docs/design.md` §1, `prompt-builder/docs/conventions.md`,
//! Where things go).
//!
//! The screens a person sees are not this crate's; it is the world's side
//! of the platform only. Transcription is `srava-utterance` over
//! `srava-speech`, one engine on every platform. Which sounds the moments
//! make is the platform's; that they are sounded at all is the contract's.
//!
//! **The platform is reached through a Swift helper, not through bindings.**
//! `build.rs` compiles `helper/main.swift` into `OUT_DIR` and this crate runs
//! it: geometry as JSON, a capture as PNG on stdout, chord edges as lines
//! on stdout. Exit codes are the error channel — 0 success, 1 unavailable, 2
//! refused, where 2 is reserved for a grant a person must go and give.
//!
//! That is why this crate keeps `#![forbid(unsafe_code)]` where the
//! conventions would excuse it: the process boundary *is* the binding, and
//! the `unsafe` a native adapter would carry lives in Swift instead.
//!
//! `model` converts what the helper says into Prompt Builder's types and is pure. That is
//! where the mistakes live, so that is the part with tests.

#![forbid(unsafe_code)]

pub mod capture;
pub mod chord;
mod grants;
pub mod model;
mod png;
pub mod sound;

/// Where `build.rs` put the Swift helper, as an absolute path into
/// `target/`.
///
/// Exposed so a caller can check it exists before assembling anything: both
/// native operations run this binary, and a `cargo clean` or a copy to
/// another machine leaves them both pointing at nothing.
pub const HELPER_PATH: &str = env!("SRAVA_HELPER");

pub use capture::MacosCapture;
pub use chord::{Chords, MacosChord, Watching};
pub use grants::MacosGrants;
pub use sound::MacosSound;
