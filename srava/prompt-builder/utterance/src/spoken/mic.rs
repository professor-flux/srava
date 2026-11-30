//! Opening a microphone, and reading what it has heard so far.
//!
//! A trait rather than `cpal` directly, because every rule above this — the
//! cadence, the accumulation, what happens when a grant is refused — is
//! testable without a microphone, and a test that needs one is not a test in
//! this repository (see `docs/conventions.md`).

use std::sync::Arc;

use thiserror::Error;

/// Why a microphone could not be opened.
///
/// Each of these becomes `GaveUp` at the port. They are distinguished here so
/// a person can be told which one happened.
#[derive(Debug, Error)]
pub enum MicError {
    /// A person said no, or has not been asked yet and the ask was declined.
    #[error("microphone access was refused")]
    Refused,
    /// Nothing to record from.
    #[error("no input device")]
    NoDevice,
    #[error("the microphone failed")]
    Failed(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Something that can be recorded from.
pub trait Microphone: Send + Sync {
    /// Begin recording. On macOS this is the call that prompts for the grant,
    /// which is why it happens at the first gesture rather than at startup.
    ///
    /// # Errors
    ///
    /// [`MicError`] when there is no device, or a person refused.
    fn open(&self) -> Result<Box<dyn Recording>, MicError>;
}

/// A recording in progress.
///
/// There is no `close`: dropping the recording stops the device, because the
/// thing holding it open is a field of the implementation. A `close` that
/// every implementation left empty would assert a discipline nothing keeps.
pub trait Recording: Send {
    /// Everything heard so far, from the start of the recording — never the
    /// newest fragment alone. The port requires cumulative words, and whisper
    /// is accurate because it sees the whole utterance.
    fn samples(&self) -> Vec<f32>;

    /// Where each buffer's loudness is observed as it arrives, so the source
    /// can report the room's peak without taking the samples.
    fn peak(&self) -> Arc<super::level::Peak>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A microphone failure keeps what caused it: flattened to a string, a
    /// person cannot be told any more than the top line already said.
    #[test]
    fn a_failure_keeps_what_caused_it() {
        let failed = MicError::Failed("device gone".into());
        assert!(
            std::error::Error::source(&failed).is_some(),
            "the cause was flattened to text"
        );
    }
}
