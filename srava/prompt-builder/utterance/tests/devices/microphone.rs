//! A microphone a test pushes samples into rather than one a person speaks to.

use std::sync::{Arc, Mutex, PoisonError};

use srava_utterance::spoken::level::{Peak, rms};
use srava_utterance::spoken::mic::{MicError, Microphone, Recording};

/// Hands out recordings whose samples a test controls.
#[derive(Debug, Default)]
pub(crate) struct StubMic {
    samples: Arc<Mutex<Vec<f32>>>,
    refuse: Mutex<Option<MicError>>,
    opens: Arc<Mutex<usize>>,
    peak: Mutex<Arc<Peak>>,
}

impl StubMic {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// What `open` will fail with, instead of succeeding.
    pub(crate) fn refuses(&self, why: MicError) {
        *self.refuse.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
    }

    /// A person spoke: these samples are appended to what is being recorded.
    pub(crate) fn hears(&self, more: &[f32]) {
        self.samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(more);
        self.peak
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .observe(rms(more));
    }

    /// How many times a recording was opened. Opening is deliberate, so a
    /// test can assert nothing was recorded without being told to.
    pub(crate) fn opens(&self) -> usize {
        *self.opens.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Microphone for StubMic {
    fn open(&self) -> Result<Box<dyn Recording>, MicError> {
        if let Some(why) = self
            .refuse
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            return Err(why);
        }
        *self.opens.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        // Emptied on open, because `Cpal` allocates a fresh buffer per
        // recording. A stub that carried the last gesture's samples into
        // this one would let a real cross-gesture leak pass a test written
        // to catch exactly that.
        self.samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let peak = Arc::new(Peak::new());
        *self.peak.lock().unwrap_or_else(PoisonError::into_inner) = Arc::clone(&peak);
        Ok(Box::new(StubRecording {
            samples: Arc::clone(&self.samples),
            peak,
        }))
    }
}

#[derive(Debug)]
struct StubRecording {
    samples: Arc<Mutex<Vec<f32>>>,
    peak: Arc<Peak>,
}

impl Recording for StubRecording {
    fn samples(&self) -> Vec<f32> {
        self.samples
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn peak(&self) -> Arc<Peak> {
        Arc::clone(&self.peak)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_recorded_until_it_is_opened() {
        let mic = StubMic::new();
        mic.hears(&[0.1, 0.2]);
        assert_eq!(mic.opens(), 0, "opening is deliberate");
    }

    #[test]
    fn a_recording_carries_everything_heard_so_far() {
        let mic = StubMic::new();
        let recording = mic.open().expect("an open microphone");
        mic.hears(&[0.1, 0.2]);
        assert_eq!(recording.samples(), vec![0.1, 0.2]);
        mic.hears(&[0.3]);
        assert_eq!(
            recording.samples(),
            vec![0.1, 0.2, 0.3],
            "everything so far, never the newest fragment alone"
        );
    }

    /// The property that makes this stub faithful to `Cpal`: each recording
    /// starts empty, so no gesture can see the one before it.
    #[test]
    fn opening_again_starts_from_nothing() {
        let mic = StubMic::new();
        let first = mic.open().expect("an open microphone");
        mic.hears(&[0.1, 0.2]);
        assert_eq!(first.samples(), vec![0.1, 0.2]);

        let second = mic.open().expect("an open microphone");
        assert!(
            second.samples().is_empty(),
            "a new recording must not carry the last one's audio"
        );
    }

    #[test]
    fn a_refused_microphone_reports_why() {
        let mic = StubMic::new();
        mic.refuses(MicError::Refused);
        assert!(matches!(mic.open(), Err(MicError::Refused)));
    }
}
