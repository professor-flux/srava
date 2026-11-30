//! Turning samples into text.
//!
//! A trait for the same reason `mic` is one: everything that decides *when* to
//! transcribe is testable without a model file, and the model file is 141 MiB.

use thiserror::Error;

/// Why samples could not become text.
#[derive(Debug, Error)]
pub enum TranscribeError {
    #[error("no model file")]
    NoModel,
    /// The file is present but not a model — a truncated download, most
    /// likely. Distinguished from `NoModel` because the remedy differs.
    #[error("the model file is corrupt")]
    Corrupt,
    #[error("transcription failed")]
    Failed(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Something that can turn samples into text.
pub trait Transcriber: Send + Sync {
    /// Transcribe `samples` — the whole utterance so far, not an increment.
    ///
    /// # Errors
    ///
    /// [`TranscribeError`] when the model is absent, corrupt, or fails.
    fn transcribe(&self, samples: &[f32]) -> Result<String, TranscribeError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transcription failure keeps what caused it: flattened to a string,
    /// a person cannot be told any more than the top line already said.
    #[test]
    fn a_failure_keeps_what_caused_it() {
        let failed = TranscribeError::Failed("the model would not load".into());
        assert!(
            std::error::Error::source(&failed).is_some(),
            "the cause was flattened to text"
        );
    }
}
