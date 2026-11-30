//! A transcriber that reports what a test says it heard.

use std::sync::{Mutex, PoisonError};

use srava_utterance::spoken::model::{TranscribeError, Transcriber};

/// Reports text a test chose, and records how many samples it was given.
#[derive(Debug, Default)]
pub(crate) struct StubTranscriber {
    text: Mutex<String>,
    fail: Mutex<Option<TranscribeError>>,
    calls: Mutex<Vec<usize>>,
}

impl StubTranscriber {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// What the next transcription will return.
    pub(crate) fn hears(&self, text: &str) {
        text.clone_into(&mut self.text.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// What the next transcription will fail with.
    pub(crate) fn fails(&self, why: TranscribeError) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
    }

    /// The sample count of each call, in order.
    pub(crate) fn calls(&self) -> Vec<usize> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Transcriber for StubTranscriber {
    fn transcribe(&self, samples: &[f32]) -> Result<String, TranscribeError> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(samples.len());
        if let Some(why) = self
            .fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            return Err(why);
        }
        Ok(self
            .text
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reports_what_a_test_told_it() {
        let stub = StubTranscriber::new();
        stub.hears("what is this");
        assert_eq!(stub.transcribe(&[0.1]).expect("text"), "what is this");
    }

    #[test]
    fn every_call_records_how_much_it_was_given() {
        let stub = StubTranscriber::new();
        let _ = stub.transcribe(&[0.1, 0.2]);
        let _ = stub.transcribe(&[0.1, 0.2, 0.3]);
        assert_eq!(
            stub.calls(),
            vec![2, 3],
            "the whole buffer grows; it is never reset between calls"
        );
    }

    #[test]
    fn a_failure_is_reported_once_and_then_cleared() {
        let stub = StubTranscriber::new();
        stub.fails(TranscribeError::NoModel);
        assert!(matches!(
            stub.transcribe(&[0.1]),
            Err(TranscribeError::NoModel)
        ));
        assert!(stub.transcribe(&[0.1]).is_ok(), "one failure, not a mode");
    }
}
