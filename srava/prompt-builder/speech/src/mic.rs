//! The real microphone, through `cpal`.
//!
//! What a microphone is — `Microphone`, `Recording`, `MicError` — is
//! `srava_utterance::spoken::mic`'s, so every rule above this is testable
//! without the device this crate reaches.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use cpal::FromSample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use srava_utterance::spoken::level::Peak;
use srava_utterance::spoken::mic::{MicError, Microphone, Recording};
use tracing::{debug, warn};

/// What whisper expects.
const WHISPER_RATE: u32 = 16_000;

/// The longest utterance kept, in seconds: the source's own, which ends the
/// question when it is reached. Held here too so memory is bounded whatever
/// reads the recording; what it drops is only what arrives between the
/// source seeing the longest and its final pass.
const LONGEST_SECONDS: usize = srava_utterance::spoken::LONGEST_SECONDS;

/// How much the audio thread can hand over before the reader collects it, in
/// seconds. The reader collects on every pass, and a pass is the cadence plus
/// however long whisper takes; this is well past both.
const RING_SECONDS: usize = 30;

/// The real microphone.
///
/// Which device it opens is chosen at run time and takes effect at the next
/// `open`; a recording already open keeps the device it began on.
#[derive(Debug, Default)]
pub struct Cpal {
    /// The id of the chosen device, as `cpal` prints it; `None` is the
    /// system default.
    chosen: Mutex<Option<String>>,
}

/// An input device, for a person to choose between.
#[derive(Clone, PartialEq, Eq)]
pub struct Device {
    /// What `cpal` prints for the device, stable across runs: what a choice
    /// is stored as.
    pub id: String,
    /// What the device is called, for the person.
    pub name: String,
}

impl core::fmt::Debug for Device {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Neither field: an OS names a headset after its owner.
        f.debug_struct("Device").finish_non_exhaustive()
    }
}

/// Which device a choice lands on.
#[derive(Debug, PartialEq, Eq)]
enum Pick {
    /// Nothing was chosen: the system default.
    Default,
    /// The chosen device, at this index of those available.
    Chosen(usize),
    /// A device was chosen and is not there now.
    Missing,
}

/// Where the choice `wanted` lands among the ids `available`.
fn pick(wanted: Option<&str>, available: &[String]) -> Pick {
    match wanted {
        None => Pick::Default,
        Some(id) => available
            .iter()
            .position(|a| a == id)
            .map_or(Pick::Missing, Pick::Chosen),
    }
}

impl Cpal {
    pub const fn new() -> Self {
        Self {
            chosen: Mutex::new(None),
        }
    }

    /// Records from the device with this id from the next `open` on; `None`
    /// is the system default.
    pub fn choose(&self, id: Option<String>) {
        *self.chosen.lock().unwrap_or_else(PoisonError::into_inner) = id;
    }

    /// The input devices now; empty when the host cannot say.
    pub fn devices() -> Vec<Device> {
        let Ok(devices) = cpal::default_host().input_devices() else {
            return Vec::new();
        };
        devices
            .filter_map(|device| {
                Some(Device {
                    id: device.id().ok()?.to_string(),
                    name: device.description().ok()?.name().to_owned(),
                })
            })
            .collect()
    }
}

/// Reported rather than returned: this runs on the audio thread, after
/// `open` has already succeeded.
// By value because `cpal`'s error callback is `FnMut(Error)`; the signature
// is the trait's, not a choice made here.
#[expect(
    clippy::needless_pass_by_value,
    reason = "cpal's error callback is `FnMut(Error)`"
)]
fn report_stream_failure(e: cpal::Error) {
    tracing::warn!(error = %e, "the input stream failed");
}

impl Microphone for Cpal {
    fn open(&self) -> Result<Box<dyn Recording>, MicError> {
        let host = cpal::default_host();
        // On macOS this is the call that prompts for the grant.
        let wanted = self
            .chosen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let device = match wanted {
            None => host.default_input_device(),
            Some(wanted) => {
                let found: Vec<(String, cpal::Device)> = host
                    .input_devices()
                    .map(|all| {
                        all.filter_map(|d| Some((d.id().ok()?.to_string(), d)))
                            .collect()
                    })
                    .unwrap_or_default();
                let ids: Vec<String> = found.iter().map(|(id, _)| id.clone()).collect();
                match pick(Some(&wanted), &ids) {
                    Pick::Chosen(i) => found.into_iter().nth(i).map(|(_, d)| d),
                    Pick::Default | Pick::Missing => {
                        // Neither the id nor the name: both identify a person.
                        warn!("the chosen microphone is missing; using the default");
                        host.default_input_device()
                    }
                }
            }
        }
        .ok_or(MicError::NoDevice)?;
        let config = device
            .default_input_config()
            .map_err(cpal_error_to_mic_error)?;

        let channels = config.channels();
        let rate = config.sample_rate();
        // The format, never the device's name: an OS names a headset after
        // its owner ("Alex's AirPods"), and a name is not needed to tell a
        // built-in mic from a headset in call mode — the rate does that.
        debug!(
            channels,
            rate,
            format = ?config.sample_format(),
            "opening the microphone"
        );

        // The audio thread never waits on a lock: it pushes into a
        // single-producer ring and the reader drains it. A lock shared with
        // the reader would stall the device's callback for as long as the
        // reader held it, and the device drops whatever arrives meanwhile.
        let frame = usize::from(channels) * rate as usize;
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(frame * RING_SECONDS);
        let peak = Arc::new(Peak::new());

        // The device's own format, not an assumed one. `build_input_stream`
        // is generic over the sample type and `cpal` asserts the match
        // *inside the audio callback*: asking for `f32` from a device that
        // hands out `i16` panics on the audio thread rather than returning
        // an error. macOS usually converts to f32 for us; WASAPI and ALSA
        // report what the device actually does, so a machine that is not a
        // Mac is where the assumption would have bitten.
        //
        // Whisper wants f32, so each format is converted as it arrives —
        // `dasp_sample`, which `cpal` already depends on, defines every one
        // of these conversions.
        let format = config.sample_format();
        let stream_config: cpal::StreamConfig = config.into();

        /// One arm per sample format, each converting to `f32` on the way in.
        macro_rules! build {
            ($sample:ty) => {{
                let mut producer = producer;
                let meter = Arc::clone(&peak);
                device.build_input_stream(
                    stream_config.clone(),
                    move |data: &[$sample], _: &cpal::InputCallbackInfo| {
                        let mut squares = 0.0_f32;
                        for &sample in data {
                            let sample = f32::from_sample_(sample);
                            squares += sample * sample;
                            // A full ring means the reader has fallen thirty
                            // seconds behind; what cannot be held is dropped
                            // here rather than waited for.
                            let _ = producer.push(sample);
                        }
                        // Measured after the conversion, so the room is on
                        // one scale whatever the device's own format.
                        meter.observe(level_of(squares, data.len()));
                    },
                    report_stream_failure,
                    None,
                )
            }};
        }

        let stream = match format {
            cpal::SampleFormat::F32 => build!(f32),
            cpal::SampleFormat::F64 => build!(f64),
            cpal::SampleFormat::I8 => build!(i8),
            cpal::SampleFormat::I16 => build!(i16),
            cpal::SampleFormat::I32 => build!(i32),
            cpal::SampleFormat::I64 => build!(i64),
            cpal::SampleFormat::U8 => build!(u8),
            cpal::SampleFormat::U16 => build!(u16),
            cpal::SampleFormat::U32 => build!(u32),
            cpal::SampleFormat::U64 => build!(u64),
            // `SampleFormat` is non-exhaustive, and I24/I48 and their
            // unsigned kin have no `FromSample<f32>` in this version.
            // Refused with a reason, never with a panic on the audio thread.
            other => {
                return Err(MicError::Failed(
                    format!("the microphone reports samples as {other:?}, which srava cannot read")
                        .into(),
                ));
            }
        }
        .map_err(cpal_error_to_mic_error)?;

        stream.play().map_err(cpal_error_to_mic_error)?;

        Ok(Box::new(CpalRecording {
            _stream: stream,
            arriving: Mutex::new(consumer),
            held: Mutex::new(Vec::new()),
            longest: frame * LONGEST_SECONDS,
            capped: AtomicBool::new(false),
            loud: AtomicBool::new(false),
            peak,
            channels,
            rate,
        }))
    }
}

/// `cpal` 0.18 reports every failure through one [`cpal::Error`], distinguished
/// by [`cpal::ErrorKind`]. `MicError` keeps only the distinctions a person can
/// act on: no device, access refused, or something else went wrong.
fn cpal_error_to_mic_error(e: cpal::Error) -> MicError {
    match e.kind() {
        cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::HostUnavailable => {
            MicError::NoDevice
        }
        cpal::ErrorKind::PermissionDenied => MicError::Refused,
        _ => MicError::Failed(Box::new(e)),
    }
}

struct CpalRecording {
    /// Held because dropping it stops the stream.
    _stream: cpal::Stream,
    /// What the audio thread has pushed and the reader has not collected.
    arriving: Mutex<rtrb::Consumer<f32>>,
    /// Everything collected so far, up to `longest`.
    held: Mutex<Vec<f32>>,
    longest: usize,
    /// Whether reaching `longest` has been said, so it is said once.
    capped: AtomicBool,
    /// Whether clipping has been said, so it is said once.
    loud: AtomicBool,
    peak: Arc<Peak>,
    channels: u16,
    rate: u32,
}

impl core::fmt::Debug for CpalRecording {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never the samples: they are a person speaking.
        f.debug_struct("CpalRecording")
            .field("channels", &self.channels)
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

impl Recording for CpalRecording {
    fn samples(&self) -> Vec<f32> {
        let mut arriving = self.arriving.lock().unwrap_or_else(PoisonError::into_inner);
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let room = self.longest.saturating_sub(held.len());
        let ready = arriving.slots();
        if let Ok(chunk) = arriving.read_chunk(ready) {
            let (first, second) = chunk.as_slices();
            let kept = first.len().min(room);
            held.extend_from_slice(&first[..kept]);
            held.extend_from_slice(&second[..second.len().min(room - kept)]);
            if ready > room && !self.capped.swap(true, Ordering::Relaxed) {
                debug!("the recording reached its longest; the question has ended");
            }
            chunk.commit_all();
        }
        let mono = to_mono_16k(&held, self.channels, self.rate);
        if too_loud(&mono) && !self.loud.swap(true, Ordering::Relaxed) {
            warn!("the microphone is clipping: its input volume is set too high");
        }
        without_offset(mono)
    }

    fn peak(&self) -> Arc<Peak> {
        Arc::clone(&self.peak)
    }
}

/// The root-mean-square of a buffer, from its sum of squares.
fn level_of(squares: f32, len: usize) -> f32 {
    if len == 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a buffer is a few thousand samples, far inside f32's exact range"
    )]
    let count = len as f32;
    (squares / count).sqrt()
}

/// Interleaved device samples to the mono 16 kHz whisper expects.
///
/// Nearest-neighbour decimation rather than a filtered resample: speech is
/// well below the Nyquist limit at 16 kHz, and a filtered resample (`rubato`)
/// transcribed a recorded take word for word the same.
pub(crate) fn to_mono_16k(samples: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    if samples.is_empty() || channels == 0 || rate == 0 {
        return Vec::new();
    }

    let channels = channels as usize;
    // `channels` is a `u16` widened to `usize`; it fits `f32` exactly.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a u16 channel count fits f32 exactly"
    )]
    let divisor = channels as f32;
    let mono: Vec<f32> = samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / divisor)
        .collect();

    if rate == WHISPER_RATE {
        return mono;
    }

    let wanted = mono.len() * WHISPER_RATE as usize / rate as usize;
    (0..wanted)
        .map(|i| mono[i * rate as usize / WHISPER_RATE as usize])
        .collect()
}

/// Where the offset filter starts letting sound through, in Hz: under the
/// voice's formants, which lose less than half a decibel from 300 Hz up; a
/// low fundamental near 100 Hz loses about 2.3 dB.
const OFFSET_CUTOFF_HZ: f32 = 80.0;

/// Mono 16 kHz with any constant offset taken out, by a one-pole high-pass.
///
/// A device can hand over its signal riding on an offset: the Realtek front
/// jack this was measured on opens pinned at full scale for ~300 ms and
/// settles onto an offset larger than the voice. Whisper hears that as
/// noise, and on a recorded take removing it alone cut the word error rate
/// by a third. It is taken out over the whole buffer on every call, from
/// its first sample, so a pass is a pure function of what was recorded; in
/// place, since a pass at the longest utterance is 7.7 MB of samples.
pub(crate) fn without_offset(mut samples: Vec<f32>) -> Vec<f32> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "16,000 is far inside f32's exact range"
    )]
    let pole = (-core::f32::consts::TAU * OFFSET_CUTOFF_HZ / WHISPER_RATE as f32).exp();
    let Some(&first) = samples.first() else {
        return samples;
    };
    // Primed with the first sample, so an offset present from the start is
    // never mistaken for a step.
    let (mut before, mut out) = (first, 0.0_f32);
    for sample in &mut samples {
        out = pole * (out + *sample - before);
        before = *sample;
        *sample = out;
    }
    samples
}

/// A sample this close to full scale, or past it, is clipped.
const CLIPPED: f32 = 0.999;

/// The share of clipped samples beyond which the input itself is too loud:
/// well above a loud syllable touching full scale, far below an input
/// turned up past the device's own 0 dB, which clips most of the time.
const TOO_LOUD_SHARE: f32 = 0.01;

/// How long a device may take to settle after it opens, in 16 kHz samples:
/// half a second. The Realtek front jack this was measured on sits pinned at
/// full scale for ~300 ms and has stopped clipping by ~350 ms, at any volume.
const SETTLING: usize = WHISPER_RATE as usize / 2;

/// Whether the input is turned up so far that it clips, which nothing done
/// afterwards can undo.
///
/// The first `SETTLING` is left out: clipping there is the device settling
/// as it opens, whatever its shape, not a person too loud.
pub(crate) fn too_loud(mono: &[f32]) -> bool {
    let rest = mono.get(SETTLING..).unwrap_or_default();
    if rest.is_empty() {
        return false;
    }
    let clipped = rest.iter().filter(|s| s.abs() >= CLIPPED).count();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a share; exact counts do not matter at this threshold"
    )]
    let share = clipped as f32 / rest.len() as f32;
    share > TOO_LOUD_SHARE
}

#[cfg(test)]
// The test below counts to 48_000, far under f32's 24-bit mantissa: no loss.
#[expect(
    clippy::cast_precision_loss,
    reason = "the test counts to 48,000, far inside f32's mantissa"
)]
mod tests {
    use super::*;

    /// A microphone unplugged since it was chosen must not leave the person
    /// with none: the default answers instead.
    #[test]
    fn a_missing_chosen_device_falls_back_to_the_default() {
        assert_eq!(
            pick(Some("coreaudio:9"), &["coreaudio:1".into()]),
            Pick::Missing
        );
        assert_eq!(
            pick(
                Some("coreaudio:1"),
                &["coreaudio:0".into(), "coreaudio:1".into()]
            ),
            Pick::Chosen(1)
        );
        assert_eq!(pick(None, &["coreaudio:1".into()]), Pick::Default);
    }

    /// A choice is kept until the next `open` reads it, and choosing none
    /// puts the default back.
    #[test]
    fn a_choice_is_kept_for_the_next_open() {
        let mic = Cpal::new();
        let kept = |mic: &Cpal| mic.chosen.lock().expect("the choice").clone();
        assert_eq!(kept(&mic), None);
        mic.choose(Some("coreaudio:1".into()));
        assert_eq!(kept(&mic).as_deref(), Some("coreaudio:1"));
        mic.choose(None);
        assert_eq!(kept(&mic), None);
    }

    #[test]
    fn a_device_debugs_without_its_name() {
        let d = Device {
            id: "x:1".into(),
            name: "Alex's AirPods".into(),
        };
        let shown = format!("{d:?}");
        assert!(!shown.contains("Alex"));
        assert!(!shown.contains("x:1"));
    }

    /// whisper wants 16 kHz mono. A device that hands over 48 kHz stereo is
    /// the common case, not the exception, and feeding it through unchanged
    /// produces text that is wrong in a way nothing else reveals.
    #[test]
    fn stereo_becomes_mono_by_averaging_the_channels() {
        let interleaved = [1.0, 0.0, 1.0, 0.0];
        let mono = to_mono_16k(&interleaved, 2, 16_000);
        assert_eq!(mono, vec![0.5, 0.5]);
    }

    #[test]
    fn a_higher_rate_is_decimated_to_sixteen_kilohertz() {
        let samples: Vec<f32> = (0..48_000).map(|i| i as f32).collect();
        let mono = to_mono_16k(&samples, 1, 48_000);
        assert_eq!(mono.len(), 16_000, "one second at 16 kHz");
    }

    #[test]
    fn sixteen_kilohertz_mono_is_left_alone() {
        let samples = vec![0.1, 0.2, 0.3];
        assert_eq!(to_mono_16k(&samples, 1, 16_000), samples);
    }

    #[test]
    fn nothing_recorded_converts_to_nothing() {
        assert!(to_mono_16k(&[], 2, 48_000).is_empty());
    }

    /// One second of a tone at 16 kHz, at `amplitude`.
    fn tone(hz: f32, amplitude: f32) -> Vec<f32> {
        (0..16_000)
            .map(|i| amplitude * (core::f32::consts::TAU * hz * i as f32 / 16_000.0).sin())
            .collect()
    }

    fn peak_of(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn mean_of(samples: &[f32]) -> f32 {
        samples.iter().sum::<f32>() / samples.len() as f32
    }

    /// The Realtek front jack this was measured on opens pinned at full
    /// scale for ~300 ms, then settles onto an offset as large as the voice
    /// riding on it. Within 100 ms of the pinned start ending, the offset is
    /// gone and the voice is left.
    #[test]
    fn the_offset_left_after_a_pinned_start_never_reaches_whisper() {
        let mut recorded = vec![-1.0; 4_800];
        recorded.extend(tone(300.0, 0.05).iter().map(|s| s - 0.05));
        let out = without_offset(recorded);
        let settled = &out[4_800 + 1_600..];
        assert!(
            mean_of(settled).abs() < 0.001,
            "an offset survived: {}",
            mean_of(settled)
        );
        assert!(peak_of(settled) > 0.04, "the voice went with it");
    }

    /// The bottom of the voice's formants, 300 Hz, loses under half a
    /// decibel (0.951 of its level); a low fundamental near 100 Hz loses
    /// about 2.3 dB, which whisper's own normalisation absorbs.
    #[test]
    fn speech_passes_the_offset_filter_within_half_a_decibel() {
        let out = without_offset(tone(300.0, 0.5));
        let kept = peak_of(&out[1_600..]) / 0.5;
        assert!(kept > 0.94, "the voice kept only {kept:.3} of its level");
    }

    #[test]
    fn nothing_recorded_filters_to_nothing() {
        assert!(without_offset(Vec::new()).is_empty());
    }

    /// An input turned up far past the device's own 0 dB swings past full
    /// scale for most of every second; nothing done afterwards recovers it,
    /// so it is said.
    #[test]
    fn a_microphone_clipping_throughout_is_too_loud() {
        let clipped: Vec<f32> = tone(300.0, 2.3)
            .iter()
            .map(|s| s.clamp(-1.0, 1.0))
            .collect();
        assert!(too_loud(&clipped));
    }

    /// The same Realtek jack opens pinned at full scale for ~300 ms at any
    /// volume. That start is the device settling, not a person too loud.
    #[test]
    fn the_start_pinned_at_full_scale_is_not_too_loud() {
        let mut settling = vec![-1.0; 4_800];
        settling.extend(tone(300.0, 0.1));
        assert!(!too_loud(&settling));
    }

    /// The settling is a stretch of time, not a run of pinned samples: a
    /// few quiet samples before it, or one that dips just under full scale
    /// inside it, still leave it the device's and not a person's.
    #[test]
    fn a_settling_start_that_is_not_one_unbroken_run_is_not_too_loud() {
        let mut settling = vec![0.0; 10];
        settling.extend(vec![-1.0; 2_000]);
        settling.push(-0.998);
        settling.extend(vec![-1.0; 2_800]);
        settling.extend(tone(300.0, 0.1));
        assert!(!too_loud(&settling));
    }

    /// A loud syllable touching full scale now and then is speech, not a
    /// device turned up too far.
    #[test]
    fn a_peak_touching_full_scale_now_and_then_is_not_too_loud() {
        let mut voice = tone(300.0, 0.3);
        for s in voice.iter_mut().step_by(1_000) {
            *s = 1.0;
        }
        assert!(!too_loud(&voice));
    }

    #[test]
    fn nothing_recorded_is_not_too_loud() {
        assert!(!too_loud(&[]));
    }
}
