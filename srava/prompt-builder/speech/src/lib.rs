//! The microphone and the transcription engine: `cpal` and whisper.cpp,
//! behind the traits `srava-utterance` defines.
//!
//! Split from `srava-utterance` so that what a spoken utterance means — the
//! cadence, the accumulation, the peak — builds and tests with no C++
//! toolchain. This is the one crate that builds whisper.cpp.

#![forbid(unsafe_code)]

pub mod fetch;
pub mod mic;
pub mod model;

pub use mic::{Cpal, Device};
pub use model::Whisper;
