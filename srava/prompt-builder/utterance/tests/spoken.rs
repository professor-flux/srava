//! Drives `Spoken`'s cadence through `StubMic` and `StubTranscriber` rather
//! than a microphone or a model.
//!
//! The two substitutes are in `devices`, beside this test: nothing else
//! drives them.

// A second of silence at 16 kHz, inline, stands in for a person holding the
// chord — this file is never shipped, so the stack cost is nobody's problem.
#![expect(
    clippy::large_stack_arrays,
    reason = "a second of samples as a literal; this file never ships"
)]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

mod devices;

use devices::microphone::StubMic;
use devices::transcriber::StubTranscriber;
use srava_prompt_builder::{Emit, Heard, Speech, Text};
use srava_utterance::spoken::mic::MicError;
use srava_utterance::spoken::{Spoken, mic, model};

/// A cadence short enough that a test does not wait on a real one.
const QUICK: Duration = Duration::from_millis(20);

#[derive(Default)]
struct Seen(Mutex<Vec<Heard>>);

impl Seen {
    fn seen(&self) -> Vec<Heard> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn watched() -> (Arc<StubMic>, Arc<StubTranscriber>, Spoken, Arc<Seen>) {
    let mic = Arc::new(StubMic::new());
    let transcriber = Arc::new(StubTranscriber::new());
    let spoken = Spoken::with_cadence(
        Arc::clone(&mic) as Arc<dyn mic::Microphone>,
        Arc::clone(&transcriber) as Arc<dyn model::Transcriber>,
        QUICK,
    );
    (mic, transcriber, spoken, Arc::new(Seen::default()))
}

fn emit(heard: &Arc<Seen>) -> Emit<Heard> {
    let sink = Arc::clone(heard);
    Arc::new(move |e| {
        sink.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(e);
    })
}

/// Waits until `has` is true, or the deadline passes. Polling rather than
/// sleeping a fixed time: a fixed sleep is either flaky or slow.
fn until(has: impl Fn() -> bool) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        if has() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Starts `source` and waits for it to open the microphone, which it does on
/// a thread of its own — so a test that pushes samples before the open lands
/// would push them into a recording that does not exist yet.
fn started(source: &dyn Speech, mic: &StubMic, emit: Emit<Heard>) {
    let before = mic.opens();
    source.start(emit);
    assert!(
        until(|| mic.opens() > before),
        "the microphone never opened"
    );
}

fn text(s: &str) -> Text {
    Text::new(s)
}

/// Holds the reporting thread a while after it reports a `Final`, so
/// anything that thread does after reporting has not happened yet when the
/// test looks.
fn held_after_final(heard: &Arc<Seen>) -> Emit<Heard> {
    let sink = Arc::clone(heard);
    Arc::new(move |e| {
        let last = matches!(e, Heard::Final(_));
        sink.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(e);
        if last {
            std::thread::sleep(Duration::from_millis(300));
        }
    })
}

#[test]
fn nothing_is_recorded_until_a_gesture_opens_one() {
    let (mic, _, _spoken, _heard) = watched();
    assert_eq!(mic.opens(), 0, "a source that recorded always is a bug");
}

#[test]
fn starting_opens_the_microphone() {
    let (mic, _, spoken, heard) = watched();
    spoken.start(emit(&heard));
    assert!(until(|| mic.opens() == 1), "the microphone was not opened");
    spoken.stop();
}

#[test]
fn words_arrive_while_the_chord_is_held() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("what is this");
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 16_000]);

    assert!(
        until(|| heard.seen().iter().any(|e| matches!(e, Heard::Words(_)))),
        "no partial words arrived: {:?}",
        heard.seen()
    );
    spoken.stop();
}

#[test]
fn every_transcription_is_given_the_whole_buffer() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("hello");
    started(&spoken, &mic, emit(&heard));

    mic.hears(&[0.1; 100]);
    assert!(until(|| !transcriber.calls().is_empty()));
    mic.hears(&[0.1; 100]);
    assert!(until(|| transcriber.calls().len() >= 2));
    spoken.stop();

    let calls = transcriber.calls();
    assert!(
        calls.windows(2).all(|w| w[1] >= w[0]),
        "the buffer must never shrink between calls: {calls:?}"
    );
}

#[test]
fn sealed_stopping_reports_a_final_rather_than_discarding() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("what is this");
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 16_000]);
    spoken.stop();

    assert!(
        until(|| heard
            .seen()
            .iter()
            .any(|e| e == &Heard::Final(Some(text("what is this"))))),
        "stop must end with a Final, or every gesture waits it out: {:?}",
        heard.seen()
    );
}

/// Reaching the longest ends the question with the chord still held: its
/// final arrives with nothing stopped, rather than the rest being dropped
/// unseen.
#[test]
fn heard_the_longest_utterance_ends_itself_with_a_final() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("a long question");
    started(&spoken, &mic, held_after_final(&heard));
    mic.hears(&vec![
        0.1;
        srava_utterance::spoken::LONGEST_SECONDS * 16_000
    ]);

    assert!(
        until(|| heard
            .seen()
            .contains(&Heard::Final(Some(text("a long question"))))),
        "the longest utterance did not end itself: {:?}",
        heard.seen()
    );
    assert!(
        !spoken.is_listening(),
        "nothing is gathered past the longest"
    );
    spoken.stop();
}

/// A pass that heard nothing reports nothing: `Words` is only ever words.
#[test]
fn a_pass_that_heard_nothing_reports_no_words() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("   ");
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 100]);
    assert!(until(|| transcriber.calls().len() >= 2));
    spoken.stop();
    assert!(until(|| heard.seen().contains(&Heard::Final(None))));
    assert!(
        !heard.seen().iter().any(|e| matches!(e, Heard::Words(_))),
        "silence was reported as words: {:?}",
        heard.seen()
    );
}

#[test]
fn sealed_silence_still_reports_a_final_with_no_words() {
    let (_, transcriber, spoken, heard) = watched();
    transcriber.hears("   ");
    spoken.start(emit(&heard));
    spoken.stop();

    assert!(
        until(|| heard.seen().contains(&Heard::Final(None))),
        "whitespace alone is not words: {:?}",
        heard.seen()
    );
}

#[test]
fn chord_a_refused_microphone_gives_up_rather_than_hanging() {
    let (mic, _, spoken, heard) = watched();
    mic.refuses(MicError::Refused);
    spoken.start(emit(&heard));

    assert!(
        until(|| heard.seen().contains(&Heard::GaveUp)),
        "a refused grant must end the gesture: {:?}",
        heard.seen()
    );
}

#[test]
fn chord_a_missing_model_gives_up() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.fails(model::TranscribeError::NoModel);
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 16_000]);

    assert!(
        until(|| heard.seen().contains(&Heard::GaveUp)),
        "a missing model must end the gesture: {:?}",
        heard.seen()
    );
}

/// The leak this guards against is *audio*, not text, so it is asserted on
/// the sample counts the transcriber was given — which the stub records but
/// does not choose. Asserting on the returned text instead would pass no
/// matter what leaked: the stub returns whatever it was last told to say,
/// regardless of the samples handed to it.
#[test]
fn moment_a_new_start_hears_nothing_the_last_one_heard() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("first");
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 100]);
    spoken.stop();
    assert!(until(|| heard
        .seen()
        .iter()
        .any(|e| matches!(e, Heard::Final(_)))));

    let first_calls = transcriber.calls();
    let largest_first = first_calls.iter().copied().max().unwrap_or(0);
    assert!(
        largest_first >= 100,
        "the first gesture should have been given its 100 samples: {first_calls:?}"
    );

    let second = Arc::new(Seen::default());
    transcriber.hears("second");
    started(&spoken, &mic, emit(&second));
    mic.hears(&[0.2; 10]);
    spoken.stop();

    assert!(
        until(|| second.seen().iter().any(|e| matches!(e, Heard::Final(_)))),
        "the second gesture reported nothing"
    );

    // Every pass belonging to the second gesture saw at most its own ten
    // samples. Had the first gesture's buffer survived, these would start
    // at 100 or more.
    let second_calls = &transcriber.calls()[first_calls.len()..];
    assert!(
        !second_calls.is_empty(),
        "the second gesture transcribed nothing"
    );
    assert!(
        second_calls.iter().all(|&n| n <= 10),
        "the second gesture was given the first's audio: {second_calls:?} after {first_calls:?}"
    );
}

/// A new start ends the last session rather than leaving it gathering: the
/// last one's `Final` arrives through the last one's `Emit`, and nothing
/// more is gathered for it.
#[test]
fn moment_a_new_start_ends_the_last_session() {
    let (mic, transcriber, spoken, first) = watched();
    transcriber.hears("first");
    started(&spoken, &mic, emit(&first));
    mic.hears(&[0.1; 100]);

    let second = Arc::new(Seen::default());
    started(&spoken, &mic, emit(&second));
    assert!(
        until(|| first.seen().iter().any(|e| matches!(e, Heard::Final(_)))),
        "the last session was left gathering: {:?}",
        first.seen()
    );
    spoken.stop();
}

#[test]
fn stopping_without_starting_reports_nothing() {
    let (_, _, spoken, heard) = watched();
    spoken.stop();
    assert!(heard.seen().is_empty());
}

/// A person's words are not diagnostics.
#[test]
fn debug_never_prints_what_was_said() {
    let (mic, transcriber, spoken, heard) = watched();
    transcriber.hears("my private question");
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.1; 100]);
    assert!(until(|| !transcriber.calls().is_empty()));

    let printed = format!("{spoken:?}");
    spoken.stop();
    assert!(
        !printed.contains("private"),
        "Debug leaked a person's words: {printed}"
    );
}

/// A gesture made before the model has loaded must say so, not hang. This is
/// the first-run case: the window is up, the download is not finished.
#[test]
fn chord_a_deferred_source_gives_up_until_its_model_arrives() {
    use srava_utterance::spoken::deferred::Deferred;

    let heard = Arc::new(Seen::default());
    // Never becomes ready — the model failed to load, or has not yet.
    let deferred = Deferred::loading(|| None);

    deferred.start(emit(&heard));
    assert!(
        until(|| heard.seen().contains(&Heard::GaveUp)),
        "a gesture before the model is ready must give up, not hang: {:?}",
        heard.seen()
    );

    // Stopping something that never started is not an error.
    deferred.stop();
}

/// Once the model arrives, the source behaves exactly as `Spoken` does.
#[test]
fn a_deferred_source_works_normally_once_ready() {
    use srava_utterance::spoken::deferred::Deferred;

    let mic = Arc::new(StubMic::new());
    let transcriber = Arc::new(StubTranscriber::new());
    transcriber.hears("what is this");

    let built = {
        let mic = Arc::clone(&mic);
        let transcriber = Arc::clone(&transcriber);
        Deferred::loading(move || {
            Some(Spoken::with_cadence(
                mic as Arc<dyn mic::Microphone>,
                transcriber as Arc<dyn model::Transcriber>,
                QUICK,
            ))
        })
    };

    assert!(until(|| built.is_ready()), "the model never became ready");

    let heard = Arc::new(Seen::default());
    started(&built, &mic, emit(&heard));
    mic.hears(&[0.1; 100]);
    built.stop();

    assert!(
        until(|| heard
            .seen()
            .iter()
            .any(|e| e == &Heard::Final(Some(text("what is this"))))),
        "a ready deferred source must report like any other: {:?}",
        heard.seen()
    );
}

/// A report that reaches back into the source from inside `start` finds no
/// lock held: the builder may stop speech from inside a report.
#[test]
fn a_deferred_source_reports_with_no_lock_held() {
    use srava_utterance::spoken::deferred::Deferred;
    let deferred = Arc::new(Deferred::loading(|| None));
    let (tx, rx) = std::sync::mpsc::channel();
    let inside = Arc::clone(&deferred);
    let emit: Emit<Heard> = Arc::new(move |_| {
        inside.stop();
        let _ = tx.send(());
    });
    let starting = Arc::clone(&deferred);
    std::thread::spawn(move || starting.start(emit));
    assert!(
        rx.recv_timeout(Duration::from_secs(2)).is_ok(),
        "reporting from inside start waited on the source's own lock"
    );
}

fn levels(heard: &Seen) -> usize {
    heard
        .seen()
        .iter()
        .filter(|e| matches!(e, Heard::Level(_)))
        .count()
}

#[test]
fn the_rooms_loudness_is_reported_while_the_microphone_is_open() {
    let (mic, _, spoken, heard) = watched();
    started(&spoken, &mic, emit(&heard));
    mic.hears(&[0.5; 160]);

    assert!(
        until(|| heard
            .seen()
            .iter()
            .any(|e| matches!(e, Heard::Level(l) if l.get() > 0.4))),
        "the room was never reported: {} levels",
        levels(&heard)
    );
    spoken.stop();
}

/// A negative, so it waits a fixed time: three reporting periods in which
/// nothing may arrive.
#[test]
fn no_loudness_is_reported_once_the_source_stops() {
    let (_, _, spoken, heard) = watched();
    spoken.start(emit(&heard));
    spoken.stop();
    let at_stop = levels(&heard);
    std::thread::sleep(Duration::from_millis(
        3 * srava_utterance::spoken::LOUDNESS_EVERY_MS,
    ));
    assert!(
        levels(&heard) <= at_stop + 1,
        "the room was reported after stop"
    );
}

#[test]
fn a_refused_microphone_reports_no_loudness() {
    let (mic, _, spoken, heard) = watched();
    mic.refuses(MicError::Refused);
    spoken.start(emit(&heard));
    std::thread::sleep(Duration::from_millis(
        2 * srava_utterance::spoken::LOUDNESS_EVERY_MS,
    ));
    assert_eq!(levels(&heard), 0);
}

/// A pass with nothing gathered never reaches the transcriber (`samples`
/// empty is skipped), so the final pass is the only call to fail: `stop`
/// still ends the gesture, and never reports a `Final` it does not have.
#[test]
fn chord_a_failed_last_pass_gives_up() {
    let (mic, transcriber, spoken, heard) = watched();
    started(&spoken, &mic, emit(&heard));
    transcriber.fails(model::TranscribeError::Failed("x".into()));
    spoken.stop();

    assert!(
        until(|| heard.seen().contains(&Heard::GaveUp)),
        "a failed last pass must give up: {:?}",
        heard.seen()
    );
    assert!(
        !heard.seen().iter().any(|e| matches!(e, Heard::Final(_))),
        "a failed last pass must not report Final: {:?}",
        heard.seen()
    );
}
