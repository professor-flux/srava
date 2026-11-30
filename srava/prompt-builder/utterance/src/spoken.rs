//! The spoken utterance: a microphone, transcribed on-device while a chord is
//! held.
//!
//! The obligations are the port's, and none can be enforced from above:
//!
//! - Every `Words` carries the whole utterance so far. The buffer is
//!   transcribed entire on each pass, never incrementally — which is also why
//!   whisper is accurate, so the two reasons agree.
//! - `stop` stops acquiring and never discards. The final pass runs on what
//!   was held, and `Final` is what Prompt Builder waits for.
//! - An utterance has a longest. Reaching it ends the question as `stop`
//!   would, with the chord still held, rather than dropping what follows
//!   unseen.
//! - Nothing is gathered until `start`. Something that recorded continuously
//!   would be a recording device, whatever it did with the result.
//! - A person's words never reach a log or a `Debug`.

pub mod deferred;
pub mod level;
pub mod mic;
pub mod model;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use srava_prompt_builder::nonempty::NonEmptyText;
use srava_prompt_builder::{Emit, Heard, Loudness, Speech, Text};
use tracing::{debug, info, warn};

use mic::Microphone;
use model::Transcriber;

/// How often the buffer is re-transcribed while a chord is held.
///
/// Short enough that words appear while a person is still speaking. This is
/// the interval *between* passes, not a period the passes fit inside: a pass
/// that overruns simply delays the next tick, so the real spacing is this
/// plus however long whisper takes on the machine it is running on.
const CADENCE: Duration = Duration::from_millis(500);

/// The longest utterance, in seconds. Reaching it is the source finishing on
/// its own: the final pass runs and its `Final` ends the question, which the
/// listening panel shows as the microphone stopping. Two minutes is a long
/// spoken question, and a buffer that grew for as long as a key stayed down
/// would be re-transcribed whole twice a second until memory ran out.
pub const LONGEST_SECONDS: usize = 120;

/// The same, in the mono 16 kHz samples a `Recording` returns.
const LONGEST_SAMPLES: usize = LONGEST_SECONDS * 16_000;

/// How often the room's loudness is reported while acquiring: a tenth of a
/// second, so four bars span about one spoken phrase. At a thirtieth the row
/// turned over eight times a second, which read as flicker rather than as
/// motion.
pub const LOUDNESS_EVERY_MS: u64 = 100;

/// A gesture in progress.
///
/// No `JoinHandle`: the transcription thread is detached, so there is
/// nothing here to join. Holding a handle nothing joins would claim a
/// supervision this type does not perform — see `stop`.
struct Session {
    stopping: Arc<AtomicBool>,
    /// Set by the thread as it returns, by any route — the cadence ending,
    /// a failed pass, or the final pass. Without it a gesture that gave up
    /// would leave a session installed, and `is_listening` would say a dead
    /// thread was still gathering.
    finished: Arc<AtomicBool>,
}

/// An utterance a person speaks.
pub struct Spoken {
    mic: Arc<dyn Microphone>,
    transcriber: Arc<dyn Transcriber>,
    cadence: Duration,
    session: Mutex<Option<Session>>,
}

impl core::fmt::Debug for Spoken {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Reports whether it is listening, and never what was said.
        f.debug_struct("Spoken")
            .field("listening", &self.is_listening())
            .finish_non_exhaustive()
    }
}

impl Spoken {
    pub fn new(mic: Arc<dyn Microphone>, transcriber: Arc<dyn Transcriber>) -> Self {
        Self::with_cadence(mic, transcriber, CADENCE)
    }

    /// The cadence is a parameter so a test does not wait half a second per
    /// assertion.
    pub fn with_cadence(
        mic: Arc<dyn Microphone>,
        transcriber: Arc<dyn Transcriber>,
        cadence: Duration,
    ) -> Self {
        Self {
            mic,
            transcriber,
            cadence,
            session: Mutex::new(None),
        }
    }

    /// Whether anything said now would be gathered.
    pub fn is_listening(&self) -> bool {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|s| !s.finished.load(Ordering::SeqCst))
    }
}

impl Speech for Spoken {
    fn start(&self, emit: Emit<Heard>) {
        debug!("listening for speech");

        // A new gesture starts with nothing. Whatever the last one held is
        // gone, which is what stops words from one gesture reaching another.
        //
        // The previous thread is signalled but not waited for: it holds its
        // own recording and its own `Emit`, and that `Emit` was handed out
        // for the previous gesture, so a late report is discarded by the
        // gesture it names rather than by timing. Nothing from it can
        // reach this gesture, and this gesture does not wait on it.
        //
        // The session is held from the swap to the store, so a `stop` made
        // while this runs finds either the last session or this one, and is
        // never lost between them. Nothing is emitted while it is held.
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(last) = session.take() {
            last.stopping.store(true, Ordering::SeqCst);
        }

        let stopping = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let spawned = {
            let stopping = Arc::clone(&stopping);
            let finished = Arc::clone(&finished);
            let mic = Arc::clone(&self.mic);
            let transcriber = Arc::clone(&self.transcriber);
            let cadence = self.cadence;
            let emit = Arc::clone(&emit);
            std::thread::Builder::new()
                .name("srava-transcribe".to_owned())
                .spawn(move || {
                    let last = gesture(&*mic, &*transcriber, &stopping, cadence, &emit);
                    // Finished before the last report, so a source that has
                    // said its last word is no longer listening when that
                    // word arrives.
                    stopping.store(true, Ordering::SeqCst);
                    finished.store(true, Ordering::SeqCst);
                    emit(last);
                })
                .ok()
        };

        if spawned.is_none() {
            drop(session);
            // Nothing will ever report, so the gesture must be ended or it is
            // left to time out — the same outcome as a microphone that would
            // not open.
            warn!("could not start the transcription thread");
            emit(Heard::GaveUp);
            return;
        }

        *session = Some(Session { stopping, finished });
    }

    fn stop(&self) {
        let session = self
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();

        // Signalled, never joined. `stop` is called where Prompt Builder
        // handles the chord's release, so joining here would stand it still
        // for the length of a final pass — no next press — every time a
        // person releases the chord, for as long as whisper takes on their
        // machine and their utterance.
        //
        // The thread needs no supervision to finish correctly: it owns its
        // recording, runs one last pass, closes the device, marks itself
        // finished, then reports its last words — `Final`, or `GaveUp` when
        // the last pass fails — and exits. Prompt Builder waits for that
        // report, a bounded time.
        if let Some(session) = session {
            session.stopping.store(true, Ordering::SeqCst);
        }
    }
}

/// The whole of a gesture on its thread: opens the device, listens, and
/// returns the last report for the caller to emit once the source is
/// finished.
fn gesture(
    mic: &dyn Microphone,
    transcriber: &dyn Transcriber,
    stopping: &Arc<AtomicBool>,
    cadence: Duration,
    emit: &Emit<Heard>,
) -> Heard {
    // Opened here rather than in `start`: opening a device enumerates
    // hardware and builds a stream, which can take hundreds of milliseconds,
    // and `start` runs where Prompt Builder handles the chord — the next
    // press would wait behind it.
    match open(mic, stopping, emit) {
        Opened::Recording(recording) => listen(&*recording, transcriber, stopping, cadence, emit),
        // Nothing was gathered, so this ends with `Final(None)` rather than
        // `GaveUp`, which `stop` never discards into.
        Opened::Stopped => Heard::Final(None),
        Opened::Failed => Heard::GaveUp,
    }
}

/// What reaching for the device came to.
enum Opened {
    Recording(Box<dyn mic::Recording>),
    /// Stopped before the device was reached; it was never opened.
    Stopped,
    /// It would not open, and why was logged.
    Failed,
}

/// Opens the microphone, and starts measuring the room once it is open.
///
/// The one place the stop flag is read before the device, so a stop that
/// lands at any point before it is reached is `Stopped`, never `Failed`.
fn open(mic: &dyn Microphone, stopping: &Arc<AtomicBool>, emit: &Emit<Heard>) -> Opened {
    // Stopped before the device was reached: nothing was gathered, and
    // opening it now would light the microphone for a tap.
    if stopping.load(Ordering::SeqCst) {
        return Opened::Stopped;
    }

    let recording = match mic.open() {
        Ok(recording) => recording,
        Err(why) => {
            warn!(error = %why, "the microphone could not be opened");
            return Opened::Failed;
        }
    };

    // The room, on a thread of its own: a transcription pass blocks its
    // thread for as long as whisper takes, and a waveform that froze for
    // every pass would say the microphone had stopped when it had not.
    // Failing to start it costs the waveform and nothing else.
    let peak = recording.peak();
    let room = {
        let stopping = Arc::clone(stopping);
        let emit = Arc::clone(emit);
        std::thread::Builder::new()
            .name("srava-loudness".to_owned())
            .spawn(move || report_loudness(&peak, &stopping, &emit))
    };
    if let Err(why) = room {
        warn!(error = %why, "could not start measuring the room; the waveform will be still");
    }
    Opened::Recording(recording)
}

/// The cadence, and the final pass. Runs on its own thread.
///
/// The final pass is what makes `stop` mean "stop acquiring" rather than
/// "discard": whatever was held when the flag was set is transcribed before
/// this returns. Returns the last report — `Final` or `GaveUp` — rather than
/// emitting it, so the caller can finish the source before that report
/// reaches anyone.
fn listen(
    recording: &dyn mic::Recording,
    transcriber: &dyn Transcriber,
    stopping: &AtomicBool,
    cadence: Duration,
    emit: &Emit<Heard>,
) -> Heard {
    // Poll rather than sleep the whole cadence, so `stop` is not made to wait
    // for a tick that has only just begun.
    //
    // The wait is measured against a deadline, not by adding up nominal
    // sleeps. `sleep(5ms)` returns after *at least* 5 ms, and counting each
    // as exactly 5 ms drifted the interval to ~612 ms when measured — 22%
    // over a cadence documented as 500 ms.
    let step = Duration::from_millis(5);

    while !stopping.load(Ordering::SeqCst) {
        let deadline = Instant::now() + cadence;
        while Instant::now() < deadline && !stopping.load(Ordering::SeqCst) {
            std::thread::sleep(step);
        }
        if stopping.load(Ordering::SeqCst) {
            break;
        }

        // The whole buffer, never an increment.
        let samples = recording.samples();
        if samples.is_empty() {
            continue;
        }
        if samples.len() >= LONGEST_SAMPLES {
            info!("the utterance reached its longest, and ends here");
            break;
        }
        let started = Instant::now();
        match transcriber.transcribe(&samples) {
            Ok(text) => {
                let words = NonEmptyText::new(text);
                // Whether there were words, never what they were: a person's
                // speech is not a diagnostic. The sample count and the time
                // taken are what tell a reader whether the microphone is
                // feeding this and whether a pass is keeping up with the
                // cadence it runs against.
                debug!(
                    samples = samples.len(),
                    elapsed_ms = started.elapsed().as_millis(),
                    heard = words.is_some(),
                    "a partial transcription"
                );
                // A pass that heard nothing reports nothing: `Words` is
                // everything heard so far, and silence is not words.
                if let Some(words) = words {
                    emit(Heard::Words(Text::new(words.into_string())));
                }
            }
            Err(why) => {
                warn!(%why, "transcription failed");
                return Heard::GaveUp;
            }
        }
    }

    // The final pass. Never skipped: Prompt Builder waits for the final text.
    // Timed against `FINAL_WAIT` (`prompt-builder/prompts/src/gesture.rs`):
    // that constant bounds exactly this call, from the caller's side of the
    // same release.
    let samples = recording.samples();
    let started = Instant::now();
    match transcriber.transcribe(&samples) {
        Ok(text) => {
            let words = NonEmptyText::new(text);
            debug!(
                samples = samples.len(),
                elapsed_ms = started.elapsed().as_millis(),
                heard = words.is_some(),
                "the final transcription"
            );
            Heard::Final(words.map(|w| Text::new(w.into_string())))
        }
        Err(why) => {
            warn!(%why, "the final transcription failed");
            Heard::GaveUp
        }
    }
}

/// Reports the room's peak every `LOUDNESS_EVERY_MS` until the source stops
/// acquiring. Runs on its own thread.
fn report_loudness(peak: &level::Peak, stopping: &AtomicBool, emit: &Emit<Heard>) {
    let every = Duration::from_millis(LOUDNESS_EVERY_MS);
    loop {
        std::thread::sleep(every);
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        emit(Heard::Level(Loudness::new(peak.take())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Debug, Default)]
    struct Counting(AtomicUsize);
    impl Microphone for Counting {
        fn open(&self) -> Result<Box<dyn mic::Recording>, mic::MicError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(mic::MicError::NoDevice)
        }
    }

    /// A gesture stopped before its thread reached the device never opens
    /// it: a tap does not light the microphone.
    #[test]
    fn a_stopped_gesture_never_opens_the_microphone() {
        let mic = Counting::default();
        let stopping = Arc::new(AtomicBool::new(true));
        let emit: Emit<Heard> = Arc::new(|_| {});
        assert!(matches!(open(&mic, &stopping, &emit), Opened::Stopped));
        assert_eq!(
            mic.0.load(Ordering::SeqCst),
            0,
            "the microphone was opened for a stopped gesture"
        );
    }

    struct Deaf;
    impl Transcriber for Deaf {
        fn transcribe(&self, _: &[f32]) -> Result<String, model::TranscribeError> {
            Err(model::TranscribeError::NoModel)
        }
    }

    /// A gesture stopped before its thread reached the device ends with
    /// `Final` and no words, never `GaveUp`: `stop` never discards into a
    /// failure, however late it lands before the device is opened.
    #[test]
    fn a_gesture_stopped_before_the_device_ends_with_a_final_and_no_words() {
        let stopping = Arc::new(AtomicBool::new(true));
        let emit: Emit<Heard> = Arc::new(|_| {});
        let last = gesture(
            &Counting::default(),
            &Deaf,
            &stopping,
            Duration::from_millis(1),
            &emit,
        );
        assert_eq!(last, Heard::Final(None));
    }
}
