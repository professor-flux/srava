//! How loud the room is, held at its peak between reports.
//!
//! **Peak-hold is the rule that matters.** The microphone writes roughly 48
//! buffers a second and the source reports ten times a second, so taking the
//! latest buffer would report one in five and drop the peaks of the four it
//! skipped — which is how a spoken syllable becomes a bar that missed it.
//! So each buffer is observed and the loudest since the last report is what
//! is reported.

use std::sync::atomic::{AtomicU32, Ordering};

/// The loudest buffer since the last `take`. Written from the audio thread,
/// taken from the source's own.
///
/// An atomic rather than a lock, because the writer is the device's callback
/// and must never wait. Loudness is never negative, and a non-negative
/// IEEE-754 float orders exactly as its bits do, so the maximum of the bits
/// is the bits of the maximum.
#[derive(Debug, Default)]
pub struct Peak(AtomicU32);

impl Peak {
    pub fn new() -> Self {
        Self::default()
    }

    /// One buffer's loudness. Keeps the loudest, never the latest; a NaN or
    /// anything not above zero is ignored.
    pub fn observe(&self, loudness: f32) {
        if loudness > 0.0 {
            self.0.fetch_max(loudness.to_bits(), Ordering::Relaxed);
        }
    }

    /// Takes the peak and clears it, so the next report describes the next
    /// stretch of room.
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Ordering::Relaxed))
    }
}

/// The root-mean-square of one buffer: 0 for silence, 1 for full scale.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a buffer is a few thousand samples, far inside f32's exact range"
    )]
    let count = samples.len() as f32;
    (sum / count).sqrt()
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "every value compared is one the test wrote"
)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_buffer_since_the_last_take_is_what_is_taken() {
        let peak = Peak::new();
        peak.observe(0.2);
        peak.observe(0.7);
        peak.observe(0.1);
        assert_eq!(peak.take(), 0.7, "the latest buffer, not the loudest");
    }

    #[test]
    fn taking_clears_the_peak() {
        let peak = Peak::new();
        peak.observe(0.5);
        peak.take();
        assert_eq!(peak.take(), 0.0);
    }

    #[test]
    fn a_buffer_with_no_loudness_is_ignored() {
        let peak = Peak::new();
        peak.observe(0.3);
        peak.observe(f32::NAN);
        assert_eq!(peak.take(), 0.3);
    }

    #[test]
    fn silence_has_no_loudness() {
        assert_eq!(rms(&[0.0; 64]), 0.0);
        assert_eq!(rms(&[]), 0.0);
    }

    #[test]
    fn a_full_scale_square_wave_is_one() {
        assert_eq!(rms(&[1.0, -1.0, 1.0, -1.0]), 1.0);
    }
}
