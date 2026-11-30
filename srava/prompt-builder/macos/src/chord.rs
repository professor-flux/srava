//! Observe the chord: a listen-only event tap in the helper, reaching this
//! process on the helper's own stdout.
//!
//! **No poll for the release.** A registered hotkey gives a press and no
//! release, so a platform with only that must poll for the chord being let
//! go. A tap on `flagsChanged` gives both edges while reading only the
//! modifier state — never a keystroke, never a character, and never
//! anything outside the chord.
//!
//! What it costs is an Input Monitoring grant, and no macOS route to a global
//! chord avoids that. Three findings about it live in the helper because they
//! are the helper's to handle; each one otherwise leaves the chord silently
//! and permanently dead.
//!
//! **The edges travel on a pipe, not a socket.** A pipe to a child is readable
//! by nothing but the parent, so no other process can write a `down` and make
//! srava capture the screen and open the microphone. The end of the pipe is
//! also the helper's exit, so nothing has to poll for it.

use std::io::{self, BufRead, BufReader};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};
use std::{fmt, thread};

use srava_prompt_builder::{Chord, DisplayPoints, Emit, Point, Press, Source};
use tracing::{debug, error, info, warn};

/// Where a watched position goes while the chord is held, for the drawing.
type Pointer = Arc<dyn Fn(f64, f64) + Send + Sync>;

/// Where `build.rs` put the helper.
const HELPER: &str = env!("SRAVA_HELPER");

#[derive(Debug, thiserror::Error)]
pub enum ChordError {
    #[error("the chord helper could not be started: {0}")]
    Helper(#[source] io::Error),
    /// Not a chord of modifiers. Hold-to-speak needs something holdable.
    #[error("{0:?} is not a chord of modifiers, e.g. \"ctrl+alt\"")]
    NotModifiers(String),
}

/// One word from the helper: an edge of the chord, or where the pointer went
/// while it was held.
///
/// Two kinds on one stream because there is one helper holding one tap: the
/// chord and the pointer are seen by the same `.listenOnly` tap, and a second
/// process to carry the second kind would be a second thing to keep alive and
/// to kill.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Word {
    Edge(Press),
    /// The pointer, in the desktop's own top-left coordinates as `CGEvent`
    /// gives them.
    Point(f64, f64),
}

impl fmt::Debug for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Edge(press) => f.debug_tuple("Edge").field(press).finish(),
            // Where the pointer went, never printed.
            Self::Point(..) => f.write_str("Point(..)"),
        }
    }
}

/// The helper's vocabulary is fixed, so anything else is version skew between
/// it and this parser rather than noise on the wire.
fn parse(word: &str, source: Source) -> Option<Word> {
    let word = word.trim();
    if let Some(rest) = word.strip_prefix("point ") {
        let (x, y) = rest.split_once(' ')?;
        return Some(Word::Point(x.parse().ok()?, y.parse().ok()?));
    }
    // The down edge carries where the pointer was, as whole points in the
    // desktop's own coordinates; a bare `down` is an older helper.
    if let Some(rest) = word.strip_prefix("down ") {
        let (x, y) = rest.split_once(' ')?;
        let at: Point<DisplayPoints> = Point::new(x.parse().ok()?, y.parse().ok()?);
        return Some(Word::Edge(Press::Down(source, at)));
    }
    match word {
        "up" => Some(Word::Edge(Press::Up)),
        "cancel" => Some(Word::Edge(Press::Cancel)),
        _ => None,
    }
}

/// An edge as it is logged: its kind, never where the pointer was.
const fn edge(press: &Press) -> &'static str {
    match press {
        Press::Down(..) => "down",
        Press::Up => "up",
        Press::Cancel => "cancel",
        Press::Lost => "lost",
    }
}

/// Every edge on `words`, in order, until it ends.
///
/// Apart from `start` so that the wire is testable with no helper: the helper
/// is one writer, and a `BufRead` is all that is left of it here.
fn read_edges(words: impl BufRead, source: Source, emit: &Emit<Press>, pointer: &dyn Fn(f64, f64)) {
    // By bytes, so a line that is not UTF-8 is one unrecognised word rather
    // than the end of the chord.
    for word in words.split(b'\n') {
        let Ok(word) = word else { return };
        let word = String::from_utf8_lossy(&word);
        match parse(&word, source) {
            Some(Word::Edge(event)) => {
                debug!(edge = edge(&event), "edge received from the helper");
                emit(event);
            }
            // Not logged: one line per pointer sample would be a log that
            // says where a person's hands have been.
            Some(Word::Point(x, y)) => pointer(x, y),
            // Its first word alone: a malformed `down` or `point` line
            // still carries where the pointer was.
            None => warn!(
                word = word.split_whitespace().next().unwrap_or(""),
                "unrecognised word from the helper"
            ),
        }
    }
}

/// The helper's exit, once its pipe has closed. Bounded: a helper that
/// closed its stdout and lived on is killed rather than waited on, so the
/// loss is still reported.
fn reap(helper: &mut Child, timeout: Duration) -> io::Result<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match helper.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(e) => {
                let _ = helper.kill();
                let _ = helper.wait();
                return Err(e);
            }
        }
        if Instant::now() >= deadline {
            let _ = helper.kill();
            return helper.wait();
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Watches a modifier chord, and reports both of its edges.
pub struct MacosChord {
    helper: Mutex<Child>,
    chord: String,
    /// Where the pointer goes while the chord is held, when anything is
    /// listening.
    ///
    /// Set rather than passed to `start`, because the chord port's signature
    /// is Prompt Builder's and a pointer is not a chord event. Nothing
    /// listens until something asks to, and a sample with nobody listening is
    /// dropped here rather than travelling any further.
    pointer: Mutex<Option<Pointer>>,
    /// Set by `stop`: from then on the chord reports nothing, not even the
    /// `Lost` of the helper exiting because it was killed.
    stopped: AtomicBool,
}

impl MacosChord {
    /// Report where the pointer goes while the chord is held.
    ///
    /// One listener: Prompt Builder's `Pointer`. Replacing it replaces it —
    /// there is one drawing at a time.
    pub fn watch_pointer(&self, listener: Pointer) {
        *self.pointer.lock().unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    /// Stop reporting. A sample arriving after this reaches nobody, which is
    /// what a gesture that has ended should cost.
    pub fn unwatch_pointer(&self) {
        *self.pointer.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn moved(&self, x: f64, y: f64) {
        let listener = self
            .pointer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(listener) = listener {
            listener(x, y);
        }
    }
}

impl fmt::Debug for MacosChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MacosChord")
            .field("chord", &self.chord)
            .finish_non_exhaustive()
    }
}

impl MacosChord {
    /// The chord being watched.
    pub fn chord(&self) -> &str {
        &self.chord
    }
}

/// Started with the helper's stdout, which it will read from.
///
/// `Chord::start` takes only an `Emit`, so the pipe is carried here
/// from `new` — spawned early, read once something is listening.
pub struct Watching {
    chord: Arc<MacosChord>,
    edges: Mutex<Option<ChildStdout>>,
    source: Source,
}

impl fmt::Debug for Watching {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watching")
            .field("chord", &self.chord.chord)
            .finish_non_exhaustive()
    }
}

impl Watching {
    /// Spawns the helper, and holds its stdout until started.
    ///
    /// # Errors
    ///
    /// [`ChordError::NotModifiers`] for an empty chord, and
    /// [`ChordError::Helper`] if the helper cannot be started at all — which
    /// is distinct from a helper that starts and then exits for want of a
    /// grant, which is not an error here but an input: once started, the
    /// source reports it as [`Press::Lost`].
    pub fn new(chord: &str, source: Source) -> Result<Self, ChordError> {
        if chord.trim().is_empty() {
            return Err(ChordError::NotModifiers(chord.to_string()));
        }

        info!(%chord, "starting the chord helper");

        let mut helper = Command::new(HELPER)
            .args(["trigger", chord])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(ChordError::Helper)?;
        let edges = helper.stdout.take();

        Ok(Self {
            chord: Arc::new(MacosChord {
                helper: Mutex::new(helper),
                chord: chord.to_string(),
                pointer: Mutex::new(None),
                stopped: AtomicBool::new(false),
            }),
            edges: Mutex::new(edges),
            source,
        })
    }
}

/// Reads `edges` on a thread `spawn` starts. A thread that cannot be
/// started is as final as one that has exited: the helper is killed and
/// reaped, and `Lost` is emitted at once, rather than leaving the chord
/// helper running with nothing left to read it.
///
/// `spawn` is a seam: `Watching::start` gives it a real
/// [`thread::Builder::spawn`], and a test gives it one that always fails, so
/// a reader that never starts is exercised with no thread left dangling.
fn read_off_thread(
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
    chord: Arc<MacosChord>,
    edges: impl BufRead + Send + 'static,
    source: Source,
    emit: Emit<Press>,
) {
    let fallback = Arc::clone(&emit);
    let fallback_chord = Arc::clone(&chord);
    let pointer_sink = Arc::clone(&chord);
    let work = move || {
        let pointer = move |x: f64, y: f64| pointer_sink.moved(x, y);
        let stopped = Arc::clone(&chord);
        let emit: Emit<Press> = Arc::new(move |press| {
            if !stopped.stopped.load(Ordering::SeqCst) {
                emit(press);
            }
        });
        read_edges(edges, source, &emit, &pointer);
        // The pipe ends only when the helper does, and a helper that has
        // exited will never send another edge. The commonest cause is a
        // missing Input Monitoring grant (exit 2), and silence alone cannot
        // be told from a chord nobody pressed, so the exit is reported as an
        // input like any other (`prompt-builder/docs/design.md` §1, `Press`).
        let status = reap(
            &mut chord.helper.lock().unwrap_or_else(PoisonError::into_inner),
            srava_process::TIMEOUT,
        );
        if chord.stopped.load(Ordering::SeqCst) {
            debug!(?status, "the chord helper exited after it was stopped");
        } else {
            error!(
                ?status,
                "the chord helper exited; srava will not see the chord again"
            );
        }
        emit(Press::Lost);
    };
    if let Err(e) = spawn(Box::new(work)) {
        error!(error = %e, "the chord could not be read; srava will not see it");
        fallback_chord.abandon();
        fallback(Press::Lost);
    }
}

impl MacosChord {
    /// Kills and reaps the helper: nothing will read it, and a helper left
    /// running unread is a tap nobody is listening to.
    fn abandon(&self) {
        let mut helper = self.helper.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = helper.kill();
        let _ = helper.wait();
    }
}

impl Watching {
    /// Never to be read: its pipe is closed and its helper killed and
    /// reaped. A later `start` does nothing.
    fn abandon(&self) {
        drop(
            self.edges
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
        self.chord.abandon();
    }
}

impl Chord for Watching {
    fn start(&self, emit: Emit<Press>) {
        let edges = self
            .edges
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(edges) = edges else {
            warn!("the chord was started twice; the second start does nothing");
            return;
        };
        read_off_thread(
            |work| {
                thread::Builder::new()
                    .name("srava-chord".into())
                    .spawn(work)
                    .map(drop)
            },
            Arc::clone(&self.chord),
            BufReader::new(edges),
            self.source,
            emit,
        );
    }

    /// Kills the helper. What it had not yet said, and its exit, are not
    /// reported.
    fn stop(&self) {
        self.chord.stopped.store(true, Ordering::SeqCst);
        self.abandon();
    }
}

/// Several chords as one chord port, each opening the source it was given:
/// `ctrl+alt` to speak and `ctrl+shift` to type
/// (`prompt-builder/docs/design.md` §2, The platform).
///
/// One helper each, because a helper watches one chord and the grant it
/// needs is the same for both. What reaches Prompt Builder is what one chord would
/// have sent: a release only from the chord whose press opened the gesture,
/// and the loss once, since both helpers go for the same missing grant — and
/// not while the other chord is held, whose release would then never come.
pub struct Chords(Vec<Watching>);

impl fmt::Debug for Chords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.0).finish()
    }
}

impl Chords {
    /// Report where the pointer goes while any of these chords is held.
    ///
    /// Every helper, because a person may mark under either chord and only
    /// the one that is held is sending anything. One listener between them:
    /// there is one sheet and one drawing at a time.
    pub fn watch_pointer(&self, listener: &Pointer) {
        for watching in &self.0 {
            watching.chord.watch_pointer(Arc::clone(listener));
        }
    }

    /// Stop reporting, on every helper.
    pub fn unwatch_pointer(&self) {
        for watching in &self.0 {
            watching.chord.unwatch_pointer();
        }
    }

    /// Spawns a helper for each chord.
    ///
    /// # Errors
    ///
    /// The first chord that cannot be watched, as [`Watching::new`].
    pub fn new(chords: &[(&str, Source)]) -> Result<Self, ChordError> {
        chords
            .iter()
            .map(|&(chord, source)| Watching::new(chord, source))
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl Chord for Chords {
    fn start(&self, emit: Emit<Press>) {
        let fallback = Arc::clone(&emit);
        let masks = self
            .0
            .iter()
            .map(|watching| modifier_mask(&watching.chord.chord))
            .collect();
        match gated(emit, Arbiter::new(masks, SETTLE)) {
            Ok(sink) => {
                for (which, watching) in self.0.iter().enumerate() {
                    watching.start(sink(which));
                }
            }
            Err(e) => {
                error!(error = %e, "the chords could not be merged; srava will not see them");
                for watching in &self.0 {
                    watching.abandon();
                }
                fallback(Press::Lost);
            }
        }
    }

    fn stop(&self) {
        for watching in &self.0 {
            watching.stop();
        }
    }
}

/// One sink per chord, passed through one `Arbiter` and then one `Gate` on
/// one thread, in the order the edges arrive. The thread owns both, so no
/// lock is held while Prompt Builder is told, and two helpers reporting at
/// once cannot leave the gate on one chord and Prompt Builder on the other.
/// The thread wakes on its own when the arbiter is holding a press back.
fn gated(emit: Emit<Press>, mut arbiter: Arbiter) -> io::Result<impl Fn(usize) -> Emit<Press>> {
    let (tx, rx) = mpsc::channel::<(usize, Press)>();
    thread::Builder::new()
        .name("srava-chords".into())
        .spawn(move || {
            let mut gate = Gate::default();
            let mut wake: Option<Instant> = None;
            loop {
                let arrived = match wake {
                    None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
                    Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                };
                let step = match arrived {
                    Ok((which, event)) => arbiter.edge(which, event, Instant::now()),
                    Err(mpsc::RecvTimeoutError::Timeout) => arbiter.tick(Instant::now()),
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                };
                wake = step.wake;
                for (which, event) in step.presses {
                    for event in gate.pass(which, event) {
                        emit(event);
                    }
                }
            }
        })?;
    Ok(move |which| -> Emit<Press> {
        let tx = tx.clone();
        Arc::new(move |event| {
            let _ = tx.send((which, event));
        })
    })
}

/// How long the smaller of two nested chords waits for the larger one.
///
/// Two keys meant as one chord land tens of milliseconds apart, so the wait
/// has to outlast that spread; and a wait is felt as lag before the
/// microphone opens once it nears a tenth of a second. 80 ms is over the
/// first and under the second. Chords that do not nest never wait.
const SETTLE: Duration = Duration::from_millis(80);

/// A chord's modifiers as bits, read the way the helper reads them
/// (`helper/main.swift`, `parseChord`): any order, case, or alias. `None`
/// for a word the helper would refuse, which then nests with nothing.
fn modifier_mask(chord: &str) -> Option<u8> {
    let mut mask = 0;
    for word in chord.split('+') {
        mask |= match word.trim().to_ascii_lowercase().as_str() {
            "super" | "cmd" | "command" => 1,
            "alt" | "option" => 2,
            "ctrl" | "control" => 4,
            "shift" => 8,
            "fn" | "function" => 16,
            _ => return None,
        };
    }
    (mask != 0).then_some(mask)
}

/// What the arbiter says to do now.
#[derive(Debug, Default, PartialEq)]
struct Step {
    /// Presses to hand on, each with the chord that made it.
    presses: Vec<(usize, Press)>,
    /// When to call `tick` if nothing arrives sooner.
    wake: Option<Instant>,
}

/// A smaller chord's `Down`, held back to see whether it grows.
#[derive(Debug)]
struct Held {
    which: usize,
    down: Press,
    until: Instant,
}

/// Which of two chords is meant when one holds all of the other's modifiers:
/// the larger. Holding `fn` on the way to `fn+shift` is not a press of `fn`.
///
/// A pure state machine over edges and time, so the timing is testable with
/// no helper and no clock. Chords that do not nest pass at once.
#[derive(Debug)]
struct Arbiter {
    masks: Vec<Option<u8>>,
    window: Duration,
    /// The smaller chord's `Down` being held back, if any.
    held: Option<Held>,
    /// The chord whose `Down` was handed on and is not yet let go.
    live: Option<usize>,
    /// Chords whose `Down` was dropped, so their release is too.
    dropped: Vec<bool>,
}

impl Arbiter {
    fn new(masks: Vec<Option<u8>>, window: Duration) -> Self {
        let dropped = vec![false; masks.len()];
        Self {
            masks,
            window,
            held: None,
            live: None,
            dropped,
        }
    }

    /// Whether chord `a`'s modifiers are strictly within chord `b`'s.
    fn within(&self, a: usize, b: usize) -> bool {
        matches!((self.masks[a], self.masks[b]), (Some(a), Some(b)) if a != b && a & b == a)
    }

    fn nests(&self, a: usize, b: usize) -> bool {
        self.within(a, b) || self.within(b, a)
    }

    /// Whether some other chord holds all of chord `which`'s modifiers.
    fn has_larger(&self, which: usize) -> bool {
        (0..self.masks.len()).any(|other| self.within(which, other))
    }

    fn step(&self, presses: Vec<(usize, Press)>) -> Step {
        Step {
            presses,
            wake: self.held.as_ref().map(|held| held.until),
        }
    }

    /// The held `Down`, handed on because nothing larger came.
    fn commit(&mut self) -> Vec<(usize, Press)> {
        let Some(held) = self.held.take() else {
            return Vec::new();
        };
        self.live = Some(held.which);
        vec![(held.which, held.down)]
    }

    fn edge(&mut self, which: usize, press: Press, now: Instant) -> Step {
        let mut out = Vec::new();
        match press {
            Press::Down(..) => {
                if let Some(held) = &self.held {
                    if self.within(held.which, which) {
                        // It grew: only the larger chord is meant.
                        self.dropped[held.which] = true;
                        self.held = None;
                    } else {
                        out.extend(self.commit());
                    }
                }
                if self.live.is_some_and(|live| self.nests(live, which)) {
                    // A gesture in flight is never abandoned for the other
                    // chord, whichever way round the two nest.
                    self.dropped[which] = true;
                } else if self.has_larger(which) {
                    self.held = Some(Held {
                        which,
                        down: press,
                        until: now + self.window,
                    });
                } else {
                    self.live = Some(which);
                    out.push((which, press));
                }
            }
            Press::Up | Press::Cancel => {
                if std::mem::take(&mut self.dropped[which]) {
                    return self.step(out);
                }
                if self.held.as_ref().is_some_and(|held| held.which == which) {
                    // A short press is still a press.
                    out.extend(self.commit());
                }
                if self.live == Some(which) {
                    self.live = None;
                }
                out.push((which, press));
            }
            Press::Lost => {
                if self.held.as_ref().is_some_and(|held| held.which == which) {
                    self.held = None;
                }
                if self.live == Some(which) {
                    self.live = None;
                }
                out.push((which, press));
            }
        }
        self.step(out)
    }

    fn tick(&mut self, now: Instant) -> Step {
        let due = self.held.as_ref().is_some_and(|held| now >= held.until);
        let presses = if due { self.commit() } else { Vec::new() };
        self.step(presses)
    }
}

/// Which of several chords' edges are one chord's.
#[derive(Debug, Default)]
struct Gate {
    /// The chord held down now, whose press opened the gesture in flight.
    held: Option<usize>,
    /// A chord was lost while another was held, and is said once that one
    /// is let go.
    deferred: bool,
    reported: bool,
}

impl Gate {
    /// What of `event`, from chord `which`, reaches Prompt Builder.
    fn pass(&mut self, which: usize, event: Press) -> Vec<Press> {
        match event {
            Press::Down(..) => {
                self.held = Some(which);
                vec![event]
            }
            // Letting go of one chord says nothing about a gesture another
            // opened: `ctrl+shift` released after `alt` joined it would
            // otherwise end the spoken gesture `ctrl+alt` just began.
            Press::Up | Press::Cancel => {
                if self.held != Some(which) {
                    return Vec::new();
                }
                self.held = None;
                let mut events = vec![event];
                if std::mem::take(&mut self.deferred) {
                    events.extend(self.lost());
                }
                events
            }
            // A chord lost under another one held would abandon a gesture
            // whose own chord still works; it waits for that release.
            Press::Lost if self.held.is_some_and(|held| held != which) => {
                self.deferred = true;
                Vec::new()
            }
            Press::Lost => {
                if self.held == Some(which) {
                    self.held = None;
                }
                self.lost()
            }
        }
    }

    /// The loss, the first time: both helpers go for the same grant.
    fn lost(&mut self) -> Vec<Press> {
        if std::mem::replace(&mut self.reported, true) {
            Vec::new()
        } else {
            vec![Press::Lost]
        }
    }
}

/// Where the pointer goes while a chord is held, in the desktop's points.
impl srava_prompt_builder::Pointer for Chords {
    fn watch(&self, emit: Emit<Point<DisplayPoints>>) {
        let listener: Pointer = Arc::new(move |x: f64, y: f64| {
            // The helper writes whole points, so nothing is lost here.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the helper writes whole points"
            )]
            emit(Point::new(x as i32, y as i32));
        });
        self.watch_pointer(&listener);
    }

    fn stop(&self) {
        self.unwatch_pointer();
    }
}

impl Drop for MacosChord {
    fn drop(&mut self) {
        // Runs only once every `Arc<MacosChord>` is gone, and the reader
        // thread holds its own for as long as it is reading — so this never
        // fires while a chord is still being watched; `Watching::abandon`
        // reaches the helper directly for that case. It also does not run
        // when srava dies by signal, which is why the helper watches for
        // its own reparenting and exits on its own.
        let mut helper = self.helper.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = helper.kill();
        let _ = helper.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_words_map_to_the_three_edges() {
        assert_eq!(
            parse("down 0 0", Source::Spoken),
            Some(Word::Edge(Press::Down(Source::Spoken, Point::new(0, 0))))
        );
        assert_eq!(parse("up", Source::Spoken), Some(Word::Edge(Press::Up)));
        assert_eq!(
            parse("cancel", Source::Spoken),
            Some(Word::Edge(Press::Cancel))
        );
    }

    /// The down edge says where the pointer was, so the listening panel can
    /// be drawn beside it before any capture lands.
    #[test]
    fn a_down_carries_where_the_pointer_was() {
        assert_eq!(
            parse("down 120 -40", Source::Spoken),
            Some(Word::Edge(Press::Down(
                Source::Spoken,
                Point::new(120, -40)
            )))
        );
    }

    /// A helper that writes a bare `down` is an older helper than this
    /// parser: version skew, never a press at the origin.
    #[test]
    fn a_down_without_a_place_is_version_skew_not_a_press() {
        assert_eq!(parse("down", Source::Spoken), None);
        assert_eq!(parse("down 12", Source::Spoken), None);
        assert_eq!(parse("down 12 x", Source::Spoken), None);
    }

    /// An edge is logged by its kind alone: a press carries where the
    /// pointer was, and a pointer position never reaches a log
    /// (`prompt-builder/docs/conventions.md`, Writing).
    #[test]
    fn an_edge_is_logged_by_its_kind_alone() {
        let press = Press::Down(Source::Spoken, Point::new(1234, -567));
        let logged = edge(&press);
        assert_eq!(logged, "down");
        assert!(!logged.contains("1234") && !logged.contains("567"));
        assert_eq!(edge(&Press::Up), "up");
        assert_eq!(edge(&Press::Cancel), "cancel");
        assert_eq!(edge(&Press::Lost), "lost");
    }

    /// Where the pointer went, on the same stream as the edges.
    #[test]
    fn a_watched_position_is_read_as_one() {
        assert_eq!(
            parse("point 840 512", Source::Spoken),
            Some(Word::Point(840.0, 512.0))
        );
        // Negative, because a second display may sit left of or above the
        // primary one and the desktop's origin is the primary's corner.
        assert_eq!(
            parse("point -20 -8", Source::Spoken),
            Some(Word::Point(-20.0, -8.0))
        );
    }

    /// A malformed position is one unrecognised word, never a point at the
    /// origin: a drawing that silently began in a corner is worse than a
    /// sample that was dropped.
    #[test]
    fn a_position_that_is_not_two_numbers_is_not_a_position() {
        for word in ["point", "point 840", "point 840 x", "point  840 512"] {
            assert_eq!(parse(word, Source::Spoken), None, "{word}");
        }
    }

    /// The source travels on the down edge and is never inferred from what
    /// arrives afterwards.
    #[test]
    fn the_source_on_the_down_edge_is_the_one_configured() {
        assert_eq!(
            parse("down 0 0", Source::Written),
            Some(Word::Edge(Press::Down(Source::Written, Point::new(0, 0))))
        );
    }

    /// Where the pointer went is what a person gave, so a word's `Debug`
    /// never prints it.
    #[test]
    fn a_pointer_word_never_prints_where_the_pointer_went() {
        let word = format!("{:?}", Word::Point(840.5, 512.25));
        assert_eq!(word, "Point(..)");
    }

    #[test]
    fn a_trailing_newline_is_not_part_of_the_word() {
        assert_eq!(parse("up\n", Source::Spoken), Some(Word::Edge(Press::Up)));
    }

    #[test]
    fn anything_else_is_ignored_rather_than_guessed() {
        assert_eq!(parse("", Source::Spoken), None);
        assert_eq!(parse("DOWN", Source::Spoken), None);
        assert_eq!(parse("release", Source::Spoken), None);
    }

    /// Two chords that share nothing, so no press waits.
    fn apart() -> Arbiter {
        Arbiter::new(
            vec![modifier_mask("ctrl+alt"), modifier_mask("ctrl+shift")],
            SETTLE,
        )
    }

    /// `fn` (chord 0) inside `fn+shift` (chord 1), the macOS defaults.
    fn nested() -> Arbiter {
        Arbiter::new(vec![modifier_mask("fn"), modifier_mask("fn+shift")], SETTLE)
    }

    fn down(source: Source) -> Press {
        Press::Down(source, Point::new(0, 0))
    }

    fn ms(base: Instant, n: u64) -> Instant {
        base + Duration::from_millis(n)
    }

    #[test]
    fn a_press_that_grows_into_the_larger_chord_fires_only_it() {
        let t = Instant::now();
        let mut arbiter = nested();
        let held = arbiter.edge(0, down(Source::Spoken), t);
        assert!(held.presses.is_empty(), "the smaller chord waits");
        assert_eq!(held.wake, Some(ms(t, 80)));

        let grown = arbiter.edge(1, down(Source::Written), ms(t, 30));
        assert_eq!(grown.presses, vec![(1, down(Source::Written))]);
        assert_eq!(grown.wake, None);

        // The window passing changes nothing, and the smaller chord's
        // release is dropped with its press.
        assert!(arbiter.tick(ms(t, 200)).presses.is_empty());
        assert!(arbiter.edge(0, Press::Up, ms(t, 300)).presses.is_empty());
        assert_eq!(
            arbiter.edge(1, Press::Up, ms(t, 310)).presses,
            vec![(1, Press::Up)]
        );
    }

    #[test]
    fn the_smaller_chord_alone_fires_after_the_settle_window() {
        let t = Instant::now();
        let mut arbiter = nested();
        arbiter.edge(0, down(Source::Spoken), t);
        assert!(arbiter.tick(ms(t, 79)).presses.is_empty(), "not yet");
        let due = arbiter.tick(ms(t, 80));
        assert_eq!(due.presses, vec![(0, down(Source::Spoken))]);
        assert_eq!(due.wake, None);
        assert_eq!(
            arbiter.edge(0, Press::Up, ms(t, 500)).presses,
            vec![(0, Press::Up)]
        );
    }

    #[test]
    fn a_short_press_of_the_smaller_chord_still_counts() {
        let t = Instant::now();
        let mut arbiter = nested();
        arbiter.edge(0, down(Source::Spoken), t);
        let released = arbiter.edge(0, Press::Up, ms(t, 40));
        assert_eq!(
            released.presses,
            vec![(0, down(Source::Spoken)), (0, Press::Up)]
        );
        assert_eq!(released.wake, None);
    }

    /// Both helpers see the same event; the larger one may report first.
    #[test]
    fn pressing_shift_before_fn_fires_only_the_larger_chord() {
        let t = Instant::now();
        let mut arbiter = nested();
        let larger = arbiter.edge(1, down(Source::Written), t);
        assert_eq!(larger.presses, vec![(1, down(Source::Written))]);
        let smaller = arbiter.edge(0, down(Source::Spoken), ms(t, 1));
        assert!(smaller.presses.is_empty(), "the gesture in flight stays");
        assert_eq!(smaller.wake, None, "and nothing is held back");
        assert!(arbiter.edge(0, Press::Up, ms(t, 200)).presses.is_empty());
        assert_eq!(
            arbiter.edge(1, Press::Up, ms(t, 210)).presses,
            vec![(1, Press::Up)]
        );
    }

    /// A gesture that began as the smaller chord is not abandoned when the
    /// larger one is completed mid-hold.
    #[test]
    fn a_committed_smaller_chord_ignores_the_larger_one_joining_it() {
        let t = Instant::now();
        let mut arbiter = nested();
        arbiter.edge(0, down(Source::Spoken), t);
        arbiter.tick(ms(t, 80));
        assert!(
            arbiter
                .edge(1, down(Source::Written), ms(t, 900))
                .presses
                .is_empty()
        );
        assert!(arbiter.edge(1, Press::Up, ms(t, 950)).presses.is_empty());
        assert_eq!(
            arbiter.edge(0, Press::Up, ms(t, 1000)).presses,
            vec![(0, Press::Up)]
        );
    }

    #[test]
    fn chords_that_do_not_nest_fire_at_once() {
        let t = Instant::now();
        let mut arbiter = apart();
        let first = arbiter.edge(0, down(Source::Spoken), t);
        assert_eq!(first.presses, vec![(0, down(Source::Spoken))]);
        assert_eq!(
            first.wake, None,
            "no wait for a chord that fits in no other"
        );
        assert_eq!(
            arbiter.edge(0, Press::Up, ms(t, 1)).presses,
            vec![(0, Press::Up)]
        );
    }

    /// The thread, not just the machine: a lone smaller chord reaches
    /// Prompt Builder by itself once the window has passed.
    #[test]
    fn the_gate_thread_wakes_by_itself_to_release_a_held_press() {
        let (tx, rx) = mpsc::channel();
        let emit: Emit<Press> = Arc::new(move |e| {
            let _ = tx.send(e);
        });
        let sink = gated(emit, nested()).expect("gated");
        let began = Instant::now();
        sink(0)(down(Source::Spoken));
        let got = rx.recv_timeout(Duration::from_secs(5)).expect("released");
        assert_eq!(got, down(Source::Spoken));
        assert!(began.elapsed() >= SETTLE, "it did not wait");
    }

    /// A cancel belongs to the chord that was pressed, just as a release
    /// does: `ctrl+shift` cancelled after `alt` joined it must not abandon
    /// the spoken gesture `ctrl+alt` began.
    #[test]
    fn a_cancel_passes_only_from_the_chord_that_was_pressed() {
        let mut gate = Gate::default();
        gate.pass(0, Press::Down(Source::Spoken, Point::new(0, 0)));
        assert!(
            gate.pass(1, Press::Cancel).is_empty(),
            "not the chord that was pressed"
        );
        assert_eq!(gate.pass(0, Press::Cancel), vec![Press::Cancel]);
    }

    /// A release belongs to the chord that was pressed, and the loss is
    /// one loss however many helpers report it.
    #[test]
    fn several_chords_reach_the_core_as_one() {
        let mut gate = Gate::default();
        let press = |source| Press::Down(source, Point::new(0, 0));
        assert_eq!(
            gate.pass(1, press(Source::Written)),
            vec![press(Source::Written)]
        );
        assert_eq!(
            gate.pass(0, press(Source::Spoken)),
            vec![press(Source::Spoken)]
        );
        assert!(
            gate.pass(1, Press::Up).is_empty(),
            "not the chord that was pressed"
        );
        assert_eq!(gate.pass(0, Press::Up), vec![Press::Up]);
        assert!(gate.pass(0, Press::Up).is_empty(), "released once");

        assert_eq!(gate.pass(0, Press::Lost), vec![Press::Lost]);
        assert!(gate.pass(1, Press::Lost).is_empty(), "shown once");
    }

    /// One helper lost while the other's chord is held waits for that
    /// release, rather than abandoning a gesture whose chord still works.
    #[test]
    fn a_chord_lost_under_another_waits_for_its_release() {
        let mut gate = Gate::default();
        gate.pass(0, Press::Down(Source::Spoken, Point::new(0, 0)));
        assert!(gate.pass(1, Press::Lost).is_empty());
        assert_eq!(gate.pass(0, Press::Up), vec![Press::Up, Press::Lost]);
    }

    /// A chord reported from inside another's report does not wait on the
    /// gate: no lock is held while Prompt Builder is told.
    #[test]
    fn a_chord_reported_from_inside_a_report_does_not_wait_on_the_gate() {
        let second: Arc<std::sync::OnceLock<Emit<Press>>> = Arc::default();
        let reach = Arc::clone(&second);
        let (tx, rx) = mpsc::channel();
        let emit: Emit<Press> = Arc::new(move |event| {
            if matches!(event, Press::Down(..))
                && let Some(other) = reach.get()
            {
                other(Press::Cancel);
            }
            let _ = tx.send(event);
        });
        let sink = gated(emit, apart()).expect("gated");
        let first = sink(0);
        let _ = second.set(sink(1));
        thread::spawn(move || first(Press::Down(Source::Spoken, Point::new(0, 0))));
        assert!(
            rx.recv_timeout(Duration::from_secs(2)).is_ok(),
            "the report waited on the gate's lock"
        );
    }

    #[test]
    fn several_chords_are_passed_on_in_the_order_they_arrive() {
        let (tx, rx) = mpsc::channel();
        let emit: Emit<Press> = Arc::new(move |e| {
            let _ = tx.send(e);
        });
        let sink = gated(emit, apart()).expect("gated");
        let down = Press::Down(Source::Spoken, Point::new(0, 0));
        sink(0)(down);
        sink(1)(Press::Up);
        sink(0)(Press::Up);
        let got: Vec<_> = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(2)).expect("passed on"))
            .collect();
        assert_eq!(got, vec![down, Press::Up]);
    }

    /// The wire between the helper's process and this one. The tap itself
    /// cannot be tested here — it needs a grant and a real keyboard — so this
    /// exercises everything on this side of it.
    #[test]
    fn edges_on_the_pipe_arrive_in_order() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit<Press> = Arc::new(move |e| {
            sink.lock().unwrap_or_else(PoisonError::into_inner).push(e);
        });

        read_edges(
            &b"down 3 4\nnoise\n\xff\xfe\nup\n"[..],
            Source::Spoken,
            &emit,
            &|_, _| {},
        );

        assert_eq!(
            *seen.lock().unwrap_or_else(PoisonError::into_inner),
            vec![Press::Down(Source::Spoken, Point::new(3, 4)), Press::Up],
            "both edges must survive the trip, in order, and nothing else — \
             a line that is not UTF-8 included"
        );
    }

    /// A helper that closed its pipe and lived on is killed, not waited on.
    #[test]
    fn a_helper_that_outlives_its_pipe_is_reaped() {
        let mut child = Command::new("sleep").arg("30").spawn().expect("sleep runs");
        let began = Instant::now();
        let status = reap(&mut child, Duration::from_millis(100)).expect("reaped");
        assert!(!status.success(), "killed, so not a clean exit");
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    /// A stopped pointer reports nothing more: a sample arriving after
    /// `unwatch_pointer` reaches nobody, which is what a gesture that has
    /// ended should cost.
    #[test]
    fn stopping_the_pointer_stops_its_reports() {
        let helper = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .spawn()
            .expect("sleep runs");
        let chord = MacosChord {
            helper: Mutex::new(helper),
            chord: "ctrl+alt".into(),
            pointer: Mutex::new(None),
            stopped: AtomicBool::new(false),
        };
        let seen = Arc::new(Mutex::new(0_u32));
        let count = Arc::clone(&seen);
        chord.watch_pointer(Arc::new(move |_, _| {
            *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        }));

        chord.moved(1.0, 2.0);
        assert_eq!(*seen.lock().unwrap_or_else(PoisonError::into_inner), 1);

        chord.unwatch_pointer();
        chord.moved(3.0, 4.0);
        assert_eq!(
            *seen.lock().unwrap_or_else(PoisonError::into_inner),
            1,
            "a sample arrived after the pointer was unwatched"
        );
    }

    /// A chord nobody can read is a lost chord: `Lost` at once, and the
    /// helper is not left running unread.
    #[test]
    fn a_chord_whose_reader_cannot_start_is_lost() {
        let helper = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .spawn()
            .expect("sleep runs");
        let chord = Arc::new(MacosChord {
            helper: Mutex::new(helper),
            chord: "ctrl+alt".into(),
            pointer: Mutex::new(None),
            stopped: AtomicBool::new(false),
        });
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit<Press> =
            Arc::new(move |e| sink.lock().unwrap_or_else(PoisonError::into_inner).push(e));
        read_off_thread(
            |_| Err(io::Error::other("no threads left")),
            Arc::clone(&chord),
            io::Cursor::new(Vec::new()),
            Source::Spoken,
            emit,
        );
        assert_eq!(
            *seen.lock().unwrap_or_else(PoisonError::into_inner),
            vec![Press::Lost]
        );
        let reaped = chord
            .helper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_wait()
            .expect("asked");
        assert!(reaped.is_some(), "the helper was left running");
    }

    /// A chord that is stopped reports nothing more: the helper it kills
    /// exits, and that exit is not a chord lost.
    #[test]
    fn a_stopped_chord_reports_nothing_more_not_even_lost() {
        use std::io::Write as _;

        let mut helper = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("cat runs");
        let mut writer = helper.stdin.take().expect("cat's stdin");
        let edges = helper.stdout.take().expect("cat's stdout");
        let watching = Watching {
            chord: Arc::new(MacosChord {
                helper: Mutex::new(helper),
                chord: "ctrl+alt".into(),
                pointer: Mutex::new(None),
                stopped: AtomicBool::new(false),
            }),
            edges: Mutex::new(None),
            source: Source::Spoken,
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit<Press> =
            Arc::new(move |e| sink.lock().unwrap_or_else(PoisonError::into_inner).push(e));
        let reader = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&reader);
        read_off_thread(
            move |work| {
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread::spawn(work));
                Ok(())
            },
            Arc::clone(&watching.chord),
            BufReader::new(edges),
            Source::Spoken,
            emit,
        );

        writer.write_all(b"down 3 4\n").expect("written");
        writer.flush().expect("flushed");
        let deadline = Instant::now() + Duration::from_secs(5);
        while seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
        {
            assert!(Instant::now() < deadline, "the press never arrived");
            thread::sleep(Duration::from_millis(10));
        }

        watching.stop();
        drop(writer);
        reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .expect("the reader started")
            .join()
            .expect("the reader ended");
        assert_eq!(
            *seen.lock().unwrap_or_else(PoisonError::into_inner),
            vec![Press::Down(Source::Spoken, Point::new(3, 4))],
            "nothing after the stop, and no Lost for the helper it killed"
        );
    }

    /// A chord that will never be read is not left running: its helper is
    /// killed and reaped, and its pipe closed, so a later start does nothing.
    #[test]
    fn an_abandoned_chord_leaves_no_helper_running() {
        let mut helper = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::piped())
            .spawn()
            .expect("sleep runs");
        let edges = helper.stdout.take();
        let watching = Watching {
            chord: Arc::new(MacosChord {
                helper: Mutex::new(helper),
                chord: "ctrl+alt".into(),
                pointer: Mutex::new(None),
                stopped: AtomicBool::new(false),
            }),
            edges: Mutex::new(edges),
            source: Source::Spoken,
        };
        watching.abandon();
        let reaped = watching
            .chord
            .helper
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_wait()
            .expect("asked");
        assert!(reaped.is_some(), "the helper was left running");
        assert!(
            watching
                .edges
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none(),
            "the pipe was left open"
        );
    }
}
