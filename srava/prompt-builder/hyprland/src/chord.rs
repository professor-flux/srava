//! The chord: Hyprland binds enter the portal's `GlobalShortcuts`
//! (`prompt-builder/docs/design.md` §2, Hyprland), and this module turns what comes back into
//! `srava_prompt_builder::Press`. The merge/gate logic below is pure and
//! tested against a fake source, the same way `srava-macos::chord::Gate`
//! is tested without a real event tap: only the portal session (`start`)
//! touches D-Bus.
//!
//! **Two ports, not one**, unlike macOS: `MacosChord`'s tap already knows
//! where the pointer is on every modifier change, so one helper feeds both
//! `Chord` and `Pointer`. The portal's `Activated`/`Deactivated` signals
//! carry no pointer at all, so `HyprlandChord` queries `ipc::cursorpos`
//! itself for a `Down`'s position, and `HyprlandPointer` polls the same
//! call on its own thread while a gesture is drawn — two ports, two
//! threads, one underlying `hyprctl` call.

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use ashpd::desktop::CreateSessionOptions;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::{Stream, StreamExt};
use srava_prompt_builder::{Chord, DisplayPoints, Emit, Point, Press, Source};
use tracing::{debug, error, warn};

use crate::ipc;
use crate::model::Bind;

/// Registered once with the portal (`register_host_app`) and matched
/// exactly, byte for byte, by every `global` bind's shortcut-id argument
/// (`register_binds`): Hyprland reports each bound shortcut as
/// `<APP_ID>:<name>` (`hyprctl globalshortcuts`), and a `global` bind whose
/// argument differs fires nothing, silently.
///
/// A D-Bus reverse-DNS id, not a free-form string: `ashpd::AppID` refuses
/// one with fewer than two `.`-separated segments. `register_host_app`
/// needs a `.desktop` file of this exact name
/// (`prompt-builder/docs/design.md` §4). Not a window class, which is a
/// different namespace with different rules.
pub const APP_ID: &str = "dev.srava.shell";

/// What the portal reports for one bound shortcut, before this module knows
/// which of srava's two chords (or neither) it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Activated(ShortcutId),
    Deactivated(ShortcutId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortcutId {
    Spoken,
    Written,
    Cancel,
}

impl ShortcutId {
    /// The bare id given to `NewShortcut::new` and reported back on
    /// `Activated`/`Deactivated`. Never `APP_ID`-prefixed: that prefix is
    /// Hyprland's own bind-table naming, not part of what the portal hands
    /// back to the client that bound the shortcut.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Spoken => "spoken",
            Self::Written => "written",
            Self::Cancel => "cancel",
        }
    }

    fn parse(id: &str) -> Option<Self> {
        match id {
            "spoken" => Some(Self::Spoken),
            "written" => Some(Self::Written),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// Turns portal edges for srava's two chords into one `Press` stream, the
/// way `srava-macos`'s `Gate` turns two helpers' edges into one. Only one
/// chord may be "held" at a time; a `Cancel` while held ends it; an edge
/// for a chord that is not the one held is ignored (mirrors
/// `a_cancel_passes_only_from_the_chord_that_was_pressed`).
#[derive(Debug, Default)]
pub(crate) struct Gate {
    held: Mutex<Option<ShortcutId>>,
}

impl Gate {
    pub(crate) fn edge(&self, edge: Edge, pointer: Point<DisplayPoints>) -> Option<Press> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        match (*held, edge) {
            (None, Edge::Activated(ShortcutId::Spoken)) => {
                *held = Some(ShortcutId::Spoken);
                Some(Press::Down(Source::Spoken, pointer))
            }
            (None, Edge::Activated(ShortcutId::Written)) => {
                *held = Some(ShortcutId::Written);
                Some(Press::Down(Source::Written, pointer))
            }
            (Some(current), Edge::Deactivated(id)) if id == current => {
                *held = None;
                Some(Press::Up)
            }
            (Some(_), Edge::Activated(ShortcutId::Cancel)) => {
                *held = None;
                Some(Press::Cancel)
            }
            _ => None, // an edge for a chord that isn't the one held, or a
                       // cancel while nothing is held: ignored, not reported.
        }
    }
}

/// Where the pointer was, queried fresh for each edge: unlike macOS's tap,
/// which already carries the pointer on every modifier change, the
/// portal's `Activated`/`Deactivated` signals carry none. A query that
/// fails (Hyprland's signature missing, `hyprctl` wedged) still lets the
/// edge through — a chord that already fired should not be swallowed for
/// a missing coordinate — reported at the origin instead, and logged so
/// the mismatch is visible.
fn pointer_now() -> Point<DisplayPoints> {
    match ipc::cursorpos() {
        Ok(pos) => Point::new(pos.x, pos.y),
        Err(e) => {
            warn!(error = %e, "could not read the pointer for a chord edge; reporting it at the origin");
            Point::new(0, 0)
        }
    }
}

/// Registers `APP_ID` with the portal, binds srava's three shortcuts, and
/// feeds every edge through `gate` until both streams end, the session is
/// lost, or `stop` is set. Runs entirely inside the caller's tokio runtime; `HyprlandChord`
/// gives it one of its own, on a thread of its own.
async fn bind_and_stream(gate: &Gate, emit: &Emit<Press>, stop: &AtomicBool) -> ashpd::Result<()> {
    ashpd::register_host_app(ashpd::AppID::from_str(APP_ID).expect("a valid app id")).await?;
    let portal = GlobalShortcuts::new().await?;
    let session = portal
        .create_session(CreateSessionOptions::default())
        .await?;
    let shortcuts = [
        NewShortcut::new(ShortcutId::Spoken.as_str(), "Ask srava (spoken)"),
        NewShortcut::new(ShortcutId::Written.as_str(), "Ask srava (written)"),
        NewShortcut::new(ShortcutId::Cancel.as_str(), "Cancel srava's gesture"),
    ];
    let request = portal
        .bind_shortcuts(
            &session,
            &shortcuts,
            None,
            ashpd::desktop::global_shortcuts::BindShortcutsOptions::default(),
        )
        .await?;
    let bound = request.response()?;
    debug!(
        count = bound.shortcuts().len(),
        "the portal accepted srava's shortcuts"
    );

    let activated = portal
        .receive_activated()
        .await?
        .map(|a| a.shortcut_id().to_owned());
    let deactivated = portal
        .receive_deactivated()
        .await?
        .map(|d| d.shortcut_id().to_owned());
    pump(activated, deactivated, gate, emit, stop).await;
    if let Err(e) = session.close().await {
        debug!(error = %e, "the portal session would not close");
    }
    Ok(())
}

/// Tells `gate` each shortcut id off `activated` and `deactivated` until
/// both streams end or `stop` is set. The ticks wake the loop to look at
/// `stop`, since a stream with nothing to say never would.
async fn pump(
    activated: impl Stream<Item = String>,
    deactivated: impl Stream<Item = String>,
    gate: &Gate,
    emit: &Emit<Press>,
    stop: &AtomicBool,
) {
    let mut activated = std::pin::pin!(activated);
    let mut deactivated = std::pin::pin!(deactivated);
    let mut activated_open = true;
    let mut deactivated_open = true;
    let mut ticks = tokio::time::interval(POLL_INTERVAL);
    while !stop.load(Ordering::SeqCst) {
        tokio::select! {
            a = activated.next(), if activated_open => match a {
                Some(id) => tell(gate, emit, "activated", &id, Edge::Activated),
                None => activated_open = false,
            },
            d = deactivated.next(), if deactivated_open => match d {
                Some(id) => tell(gate, emit, "deactivated", &id, Edge::Deactivated),
                None => deactivated_open = false,
            },
            // Wakes the loop to look at `stop`.
            _ = ticks.tick() => {}
        }
        // Both streams ended with no error of their own — a portal
        // restart or an XDPH crash tears down its side of the D-Bus
        // connection without necessarily failing an in-flight call.
        // Distinct from the `?` in `bind_and_stream` only in that nothing
        // raised `ashpd::Error`; the caller must still treat this as the
        // session being gone (see `session_ended`).
        if !activated_open && !deactivated_open {
            warn!("the portal's activated/deactivated streams both ended; the session is gone");
            break;
        }
    }
}

/// However `bind_and_stream`'s async work ends — a setup or D-Bus call
/// failing via `?`, or its loop noticing both the `activated` and
/// `deactivated` streams ended (the compositor restarting, XDPH crashing,
/// or the D-Bus connection dropping mid-hold) — the chord is gone and
/// Prompt Builder must be told exactly once. Logs the error, if there was
/// one, and returns [`Press::Lost`], so `HyprlandChord::start` cannot
/// forget to emit it on the branch that isn't an `Err`: the gesture must
/// resolve to `Lost` rather than leave Prompt Builder waiting forever on
/// an `Up` that will never arrive.
///
/// Unless the chord was stopped: then it ended because it was asked to,
/// and reports nothing more, not even `Lost`.
/// Mirrors `srava-macos::chord`'s `read_off_thread`, which emits `Lost`
/// after `reap` no matter how the helper's pipe closed, unless stopped.
fn session_ended(result: ashpd::Result<()>, stopped: bool) -> Option<Press> {
    if let Err(e) = result {
        if stopped {
            debug!(error = %e, "the portal session ended after it was stopped");
        } else {
            error!(
                error = %e,
                "the portal session ended; srava will not see the chord again"
            );
        }
    }
    (!stopped).then_some(Press::Lost)
}

/// One shortcut id off either stream, told to `gate` if it names one of
/// srava's own shortcuts, and logged rather than told if it names anything
/// else — the portal should never report an id this crate did not bind,
/// but a stray one is not a reason to stop watching the rest.
fn tell(
    gate: &Gate,
    emit: &Emit<Press>,
    which: &str,
    id: &str,
    edge: impl FnOnce(ShortcutId) -> Edge,
) {
    let Some(id) = ShortcutId::parse(id) else {
        warn!(which, id, "a shortcut srava did not bind");
        return;
    };
    if let Some(press) = gate.edge(edge(id), pointer_now()) {
        hold_for(&press);
        emit(press);
    }
}

/// The chord's edges, from the portal.
///
/// `Chord::start` is a synchronous port; the portal work is async, so it
/// runs on a thread of its own that owns a small current-thread tokio
/// runtime — the same shape
/// `srava-macos::chord::Watching` satisfies by spawning a thread per
/// helper.
///
/// Each `start` has its own stop flag, as `HyprlandPointer`'s watch has: a
/// `stop` then `start` never clears the flag the old session had not yet
/// read.
#[derive(Debug, Default)]
pub struct HyprlandChord {
    stop: Mutex<Arc<AtomicBool>>,
}

impl HyprlandChord {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Chord for HyprlandChord {
    fn start(&self, emit: Emit<Press>) {
        let stop = Arc::new(AtomicBool::new(false));
        let previous = std::mem::replace(
            &mut *self.stop.lock().unwrap_or_else(PoisonError::into_inner),
            Arc::clone(&stop),
        );
        previous.store(true, Ordering::SeqCst);
        let fallback = Arc::clone(&emit);
        let fallback_stop = Arc::clone(&stop);
        let spawned = thread::Builder::new()
            .name("srava-hyprland-portal".into())
            .spawn(move || {
                let gate = Gate::default();
                match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(runtime) => {
                        let result = runtime.block_on(bind_and_stream(&gate, &emit, &stop));
                        if let Some(press) = session_ended(result, stop.load(Ordering::SeqCst)) {
                            emit(press);
                        }
                    }
                    Err(e) => {
                        error!(
                            error = %e,
                            "the portal's runtime could not be started; srava will not see the chord"
                        );
                        if !stop.load(Ordering::SeqCst) {
                            emit(Press::Lost);
                        }
                    }
                }
            });
        if let Err(e) = spawned {
            error!(error = %e, "the chord could not be watched; srava will not see it");
            if !fallback_stop.load(Ordering::SeqCst) {
                fallback(Press::Lost);
            }
        }
    }

    /// Ends the portal session; it reports nothing more, not even `Lost`.
    fn stop(&self) {
        self.stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .store(true, Ordering::SeqCst);
    }
}

/// The submap the cancel lives in, entered while a chord is held
/// (`submap_after`). Declared with `reset` as its reset target, so Hyprland
/// leaves it by itself once its catchall fires: a srava that dies mid-hold
/// strands a person's own binds for one key press, not until a reload.
const HELD: &str = "srava-held";

/// One bind srava makes: where, with which flags, on which combination.
pub(crate) struct Wanted {
    /// `hyprctl keyword`'s name for the bind: `bindn` is non-consuming, so
    /// ctrl+shift+C still copies (`prompt-builder/docs/design.md` §2,
    /// Hyprland); `bindin` also ignores modifiers, which a catchall needs
    /// to fire while the chord is held — Hyprland matches a catchall's
    /// modmask like any bind's (v0.56.2, `KeybindManager.cpp`
    /// `handleKeybinds`).
    flags: &'static str,
    /// As `bind`/`unbind` take it: `"MODS, KEY"`.
    combination: String,
    modmask: u32,
    key: String,
    submap: &'static str,
    shortcut: ShortcutId,
}

impl Wanted {
    fn on(&self, bind: &Bind) -> bool {
        if self.key == "catchall" {
            return bind.catch_all;
        }
        !bind.catch_all && bind.modmask == self.modmask && bind.key == self.key
    }

    fn arg(&self) -> String {
        format!("{APP_ID}:{}", self.shortcut.as_str())
    }
}

/// A modifier a chord is made of, in the order a chord is written out:
/// `ctrl+alt` and `alt+ctrl` are one chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

impl Modifier {
    const ALL: [Self; 4] = [Self::Ctrl, Self::Alt, Self::Shift, Self::Super];

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.word() == name)
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Ctrl => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Super => "super",
        }
    }

    /// Hyprland's modmask bit (`hyprctl -j binds`).
    const fn mask(self) -> u32 {
        match self {
            Self::Shift => SHIFT,
            Self::Ctrl => CTRL,
            Self::Alt => ALT,
            Self::Super => SUPER,
        }
    }

    /// As a modifier of a `bind`.
    const fn name(self) -> &'static str {
        match self {
            Self::Ctrl => "CTRL",
            Self::Alt => "ALT",
            Self::Shift => "SHIFT",
            Self::Super => "SUPER",
        }
    }

    /// As the key that is pressed (the left one).
    const fn key(self) -> &'static str {
        match self {
            Self::Ctrl => "CTRL_L",
            Self::Alt => "ALT_L",
            Self::Shift => "SHIFT_L",
            Self::Super => "SUPER_L",
        }
    }
}

/// Hyprland's modmask bits (`hyprctl -j binds`).
const SHIFT: u32 = 1;
const CTRL: u32 = 4;
const ALT: u32 = 8;
const SUPER: u32 = 64;

/// A chord Hyprland cannot bind, or Hyprland itself.
#[derive(Debug, thiserror::Error)]
pub enum BindError {
    #[error("{0:?} is not two different modifiers of ctrl, alt, shift and super, joined by +")]
    NotAPair(String),
    #[error(transparent)]
    Ipc(#[from] ipc::IpcError),
}

/// Exactly two different modifiers, in the order they are written out.
fn pair(chord: &str) -> Result<(Modifier, Modifier), BindError> {
    let refused = || BindError::NotAPair(chord.to_owned());
    let mut parts = chord.split('+').map(Modifier::parse);
    let (Some(Some(a)), Some(Some(b)), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(refused());
    };
    if a == b {
        return Err(refused());
    }
    Ok((a.min(b), a.max(b)))
}

/// Both modifier orders of each chord, then the cancel.
///
/// A bare-modifier bind's firing is order-sensitive on Hyprland, and only
/// one order fires reliably per press, so both `CTRL, ALT_L` and its
/// reverse `ALT, CTRL_L` are bound (and likewise for the written chord) to
/// catch it either way.
fn wanted(speak: &str, write: &str) -> Result<Vec<Wanted>, BindError> {
    let mut binds = Vec::new();
    for (chord, shortcut) in [(speak, ShortcutId::Spoken), (write, ShortcutId::Written)] {
        let (low, high) = pair(chord)?;
        for (held, pressed) in [(low, high), (high, low)] {
            binds.push(Wanted {
                flags: "bindn",
                combination: format!("{}, {}", held.name(), pressed.key()),
                modmask: held.mask(),
                key: pressed.key().to_owned(),
                submap: "",
                shortcut,
            });
        }
    }
    binds.push(Wanted {
        flags: "bindin",
        combination: ", catchall".to_owned(),
        modmask: 0,
        key: "catchall".to_owned(),
        submap: HELD,
        shortcut: ShortcutId::Cancel,
    });
    Ok(binds)
}

/// Whether `chord` is one [`register_binds`] binds: two different
/// modifiers of `ctrl alt shift super`. The decision is `wanted`'s, made
/// with no compositor, so a caller holding its own table of chords can be
/// tested against it.
#[must_use]
pub fn can_bind(chord: &str) -> bool {
    wanted(chord, chord).is_ok()
}

/// One step of registering srava's binds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// `hyprctl keyword <name> <value>`.
    Keyword(&'static str, String),
    /// A combination srava binds that a person has binds of their own on:
    /// left as it is, reported.
    Shared(String),
}

fn srava_s(bind: &Bind) -> bool {
    bind.dispatcher == "global" && bind.arg.starts_with(&format!("{APP_ID}:"))
}

/// A bind's combination as `unbind` takes it, if every bit of its modmask
/// has a name here.
fn combination_of(bind: &Bind) -> Option<String> {
    let held: Vec<Modifier> = Modifier::ALL
        .into_iter()
        .filter(|m| bind.modmask & m.mask() != 0)
        .collect();
    let known = held.iter().fold(0, |mask, m| mask | m.mask());
    let words: Vec<&str> = held.iter().map(|m| m.name()).collect();
    (known == bind.modmask).then(|| format!("{}, {}", words.join(" "), bind.key))
}

/// What registering srava's binds does, given every bind Hyprland holds.
///
/// Hyprland stacks identical binds (every press would reach the portal once
/// per copy), and its `unbind` removes a combination from every submap,
/// whoever bound it (v0.56.2 `KeybindManager::removeKeybind` matches mods
/// and key only). So a combination holding only srava's own binds is
/// unbound and bound afresh; one holding a person's is never unbound, and
/// gets srava's bind only if it lacks one. A combination holding only
/// srava's own binds that `wanted` no longer names (a chord since changed)
/// is unbound, so a changed chord leaves no stale bind behind.
pub(crate) fn bind_plan(wanted: &[Wanted], running: &[Bind]) -> Vec<Step> {
    let mut steps = Vec::new();
    for old in running
        .iter()
        .filter(|b| srava_s(b) && !wanted.iter().any(|w| w.on(b)))
    {
        let theirs = running.iter().any(|b| {
            !srava_s(b)
                && b.catch_all == old.catch_all
                && b.modmask == old.modmask
                && b.key == old.key
        });
        if !theirs && let Some(combination) = combination_of(old) {
            let step = Step::Keyword("unbind", combination);
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
    }
    let mut submap = "";
    for wanted in wanted {
        let on: Vec<&Bind> = running.iter().filter(|b| wanted.on(b)).collect();
        let theirs = on.iter().any(|b| !srava_s(b));
        if theirs {
            steps.push(Step::Shared(wanted.combination.clone()));
            let already = on
                .iter()
                .any(|b| b.submap == wanted.submap && b.arg == wanted.arg());
            if already {
                continue;
            }
        } else if !on.is_empty() {
            steps.push(Step::Keyword("unbind", wanted.combination.clone()));
        }
        if wanted.submap != submap {
            steps.push(Step::Keyword("submap", format!("{}, reset", wanted.submap)));
            submap = wanted.submap;
        }
        steps.push(Step::Keyword(
            wanted.flags,
            format!("{}, global, {}", wanted.combination, wanted.arg()),
        ));
    }
    if !submap.is_empty() {
        steps.push(Step::Keyword("submap", "reset".to_owned()));
    }
    steps
}

/// The submap to put a person's keyboard in as `press` is told: the
/// cancel's while a chord is held, their own again when it is released or
/// cancelled. Nothing on `Lost`: the session may have ended with nothing
/// held, and a person in a submap of their own must not be thrown out of
/// it; one lost mid-hold is left by `HELD`'s own reset on the next key.
pub(crate) const fn submap_after(press: &Press) -> Option<&'static str> {
    match press {
        Press::Down(..) => Some(HELD),
        Press::Up | Press::Cancel => Some("reset"),
        Press::Lost => None,
    }
}

/// Moves the keyboard into or out of `HELD` for `press` (`submap_after`).
/// Best effort: a failure costs the cancel, or holds a person's own binds
/// off until their next key — logged, and the press is told regardless.
fn hold_for(press: &Press) {
    if let Some(submap) = submap_after(press)
        && let Err(e) = ipc::dispatch(&format!("submap {submap}"))
    {
        warn!(error = %e, submap, "the chord's submap could not be switched");
    }
}

/// Registers srava's binds (`bind_plan`) for the two chords, each written
/// as two of `ctrl alt shift super` joined by `+` (`"ctrl+alt"`); it can be
/// called again with other chords, which replace the old binds. Every
/// chord bind's shortcut-id
/// argument is `"{APP_ID}:{name}"` (see `APP_ID`'s doc) — a `global` bind
/// that doesn't match that exact string fires nothing, silently.
///
/// Not exercised against a live compositor. What it does is `bind_plan`,
/// which is tested, and the put-back after a failed change, tested through
/// `register_through`.
///
/// Nothing unbinds these at exit: srava is usually ended by being killed,
/// where no exit hook runs, and the binds left behind fire a portal
/// shortcut no session listens to and pass their key through harmlessly;
/// the next start's `bind_plan` replaces them.
///
/// # Errors
///
/// [`BindError::NotAPair`] for a chord that is not two different
/// modifiers. Otherwise the first `hyprctl` call that fails, as
/// [`ipc::binds`] and [`ipc::keyword`] — including `IpcError::NotHyprland`
/// when there is no live Hyprland to bind against.
pub fn register_binds(speak: &str, write: &str) -> Result<(), BindError> {
    register_through(&REGISTERED, speak, write, ipc::binds, ipc::keyword)
}

/// The chords last registered in full, to be put back when a change to
/// others fails part-way.
static REGISTERED: Mutex<Option<(String, String)>> = Mutex::new(None);

/// `register_binds` against any compositor, so that a step failing part-way
/// is testable. A change that fails after some of its steps binds the chords
/// last registered again, as far as the compositor allows: the caller keeps
/// running on them, and a person's next press still fires.
fn register_through(
    registered: &Mutex<Option<(String, String)>>,
    speak: &str,
    write: &str,
    binds: impl Fn() -> Result<Vec<Bind>, ipc::IpcError>,
    mut keyword: impl FnMut(&str, &str) -> Result<(), ipc::IpcError>,
) -> Result<(), BindError> {
    let outcome = register_once(speak, write, &binds, &mut keyword);
    let mut registered = registered.lock().unwrap_or_else(PoisonError::into_inner);
    match &outcome {
        Ok(()) => *registered = Some((speak.to_owned(), write.to_owned())),
        // Refused before anything was touched: nothing to put back.
        Err(BindError::NotAPair(_)) => {}
        Err(_) => {
            if let Some((speak, write)) = registered.as_ref()
                && let Err(e) = register_once(speak, write, &binds, &mut keyword)
            {
                warn!(error = %e, "the previous chords could not be bound again");
            }
        }
    }
    outcome
}

fn register_once(
    speak: &str,
    write: &str,
    binds: &impl Fn() -> Result<Vec<Bind>, ipc::IpcError>,
    keyword: &mut impl FnMut(&str, &str) -> Result<(), ipc::IpcError>,
) -> Result<(), BindError> {
    let wanted = wanted(speak, write)?;
    let registered = bind_plan(&wanted, &binds()?)
        .into_iter()
        .try_for_each(|step| match step {
            Step::Keyword(name, value) => keyword(name, &value),
            Step::Shared(combination) => {
                warn!(
                    combination,
                    "a bind of your own shares srava's chord; both fire, and srava does not remove yours"
                );
                Ok(())
            }
        });
    // A step that failed inside `HELD` would leave every later `keyword
    // bind` (a person's own, from a script) landing in srava's submap.
    if registered.is_err()
        && let Err(e) = keyword("submap", "reset")
    {
        warn!(error = %e, "Hyprland may still be adding binds to srava's submap");
    }
    Ok(registered?)
}

/// How often the pointer is polled while a chord is held: fast enough
/// (~60 Hz) that a drawing tracks the pointer smoothly, matching the rate
/// macOS's tap effectively runs at; the cost is one `hyprctl cursorpos`
/// subprocess per tick, cheap enough at this rate that srava does not
/// visibly lag it.
const POLL_INTERVAL: Duration = Duration::from_millis(16);

/// Polls `ipc::cursorpos` on a thread of its own while watched, since
/// Hyprland's `global` binds carry no pointer of their own
/// (`prompt-builder/docs/design.md` §2, Hyprland).
///
/// Each watch has its own stop flag: a `stop` then `watch` inside one tick
/// would otherwise clear the flag the old thread had not yet read, and
/// leave two threads polling.
#[derive(Debug, Default)]
pub struct HyprlandPointer {
    stop: Mutex<Arc<AtomicBool>>,
}

impl HyprlandPointer {
    pub fn new() -> Self {
        Self::default()
    }
}

impl srava_prompt_builder::Pointer for HyprlandPointer {
    fn watch(&self, emit: Emit<Point<DisplayPoints>>) {
        let stop = Arc::new(AtomicBool::new(false));
        let previous = std::mem::replace(
            &mut *self.stop.lock().unwrap_or_else(PoisonError::into_inner),
            Arc::clone(&stop),
        );
        previous.store(true, Ordering::SeqCst);
        let spawned = thread::Builder::new()
            .name("srava-hyprland-pointer".into())
            .spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    if let Ok(pos) = ipc::cursorpos() {
                        emit(Point::new(pos.x, pos.y));
                    }
                    thread::sleep(POLL_INTERVAL);
                }
            });
        if let Err(e) = spawned {
            warn!(error = %e, "the pointer could not be watched; srava will not see it move");
        }
    }

    fn stop(&self) {
        self.stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PTR: Point<DisplayPoints> = Point::new(100, 100);

    #[test]
    fn a_press_and_release_of_the_same_chord_is_down_then_up() {
        let gate = Gate::default();
        assert_eq!(
            gate.edge(Edge::Activated(ShortcutId::Spoken), PTR),
            Some(Press::Down(Source::Spoken, PTR))
        );
        assert_eq!(
            gate.edge(Edge::Deactivated(ShortcutId::Spoken), PTR),
            Some(Press::Up)
        );
    }

    #[test]
    fn a_cancel_passes_only_from_the_chord_that_was_pressed() {
        let gate = Gate::default();
        assert!(
            gate.edge(Edge::Deactivated(ShortcutId::Written), PTR)
                .is_none(),
            "nothing was held"
        );
        let _ = gate.edge(Edge::Activated(ShortcutId::Spoken), PTR);
        assert!(
            gate.edge(Edge::Deactivated(ShortcutId::Written), PTR)
                .is_none(),
            "wrong chord's release"
        );
        assert_eq!(
            gate.edge(Edge::Deactivated(ShortcutId::Spoken), PTR),
            Some(Press::Up)
        );
    }

    #[test]
    fn a_cancel_while_held_ends_it() {
        let gate = Gate::default();
        let _ = gate.edge(Edge::Activated(ShortcutId::Written), PTR);
        assert_eq!(
            gate.edge(Edge::Activated(ShortcutId::Cancel), PTR),
            Some(Press::Cancel)
        );
        // and the release that follows does nothing, since nothing is held:
        assert!(
            gate.edge(Edge::Deactivated(ShortcutId::Written), PTR)
                .is_none()
        );
    }

    #[test]
    fn pressing_a_second_chord_while_one_is_held_is_ignored() {
        let gate = Gate::default();
        let _ = gate.edge(Edge::Activated(ShortcutId::Spoken), PTR);
        assert!(
            gate.edge(Edge::Activated(ShortcutId::Written), PTR)
                .is_none()
        );
    }

    /// However `bind_and_stream`'s async work ends — a hard `Err` from a
    /// setup or D-Bus call, or a clean `Ok(())` from its loop's `else` arm
    /// when both streams end (a compositor restart, an XDPH crash, or the
    /// D-Bus connection dropping mid-hold) — `HyprlandChord::start` must
    /// emit `Press::Lost`, never leave Prompt Builder waiting forever on an
    /// `Up` that will never arrive.
    #[test]
    fn any_end_of_the_portal_session_is_lost() {
        assert_eq!(
            session_ended(Ok(()), false),
            Some(Press::Lost),
            "a clean end must still be Lost"
        );
        assert_eq!(
            session_ended(Err(ashpd::Error::NoResponse), false),
            Some(Press::Lost)
        );
    }

    fn bind(modmask: u32, key: &str, submap: &str, arg: &str) -> Bind {
        Bind {
            modmask,
            key: key.into(),
            catch_all: key == "catchall",
            submap: submap.into(),
            dispatcher: if arg.contains(':') { "global" } else { "exec" }.into(),
            arg: arg.into(),
        }
    }

    fn keyword(name: &'static str, value: &str) -> Step {
        Step::Keyword(name, value.into())
    }

    fn defaults() -> Vec<Wanted> {
        wanted("ctrl+alt", "ctrl+shift").expect("the defaults are pairs")
    }

    fn fresh_binds() -> Vec<Step> {
        vec![
            keyword("bindn", "CTRL, ALT_L, global, dev.srava.shell:spoken"),
            keyword("bindn", "ALT, CTRL_L, global, dev.srava.shell:spoken"),
            keyword("bindn", "CTRL, SHIFT_L, global, dev.srava.shell:written"),
            keyword("bindn", "SHIFT, CTRL_L, global, dev.srava.shell:written"),
            keyword("submap", "srava-held, reset"),
            keyword("bindin", ", catchall, global, dev.srava.shell:cancel"),
            keyword("submap", "reset"),
        ]
    }

    /// Every chord bind non-consuming, and the cancel a catchall
    /// that ignores modifiers — Hyprland matches a catchall's modmask like
    /// any bind's, so without `i` it never fires while the chord is held.
    #[test]
    fn a_first_start_binds_the_chord_non_consuming_and_a_cancel_that_ignores_modifiers() {
        assert_eq!(bind_plan(&defaults(), &[]), fresh_binds());
    }

    /// Hyprland stacks identical binds, so a second start replaces srava's
    /// own rather than doubling every press.
    #[test]
    fn a_restart_replaces_sravas_own_binds_instead_of_stacking_them() {
        let running = [
            bind(4, "ALT_L", "", "dev.srava.shell:spoken"),
            bind(8, "CTRL_L", "", "dev.srava.shell:spoken"),
            bind(4, "SHIFT_L", "", "dev.srava.shell:written"),
            bind(1, "CTRL_L", "", "dev.srava.shell:written"),
            bind(0, "catchall", "srava-held", "dev.srava.shell:cancel"),
        ];
        let plan = bind_plan(&defaults(), &running);
        let unbinds: Vec<&str> = plan
            .iter()
            .filter_map(|step| match step {
                Step::Keyword("unbind", value) => Some(value.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            unbinds,
            [
                "CTRL, ALT_L",
                "ALT, CTRL_L",
                "CTRL, SHIFT_L",
                "SHIFT, CTRL_L",
                ", catchall"
            ]
        );
        let rest: Vec<Step> = plan
            .into_iter()
            .filter(|step| !matches!(step, Step::Keyword("unbind", _)))
            .collect();
        assert_eq!(rest, fresh_binds());
    }

    /// `unbind` removes a combination from every submap, whoever bound it,
    /// so a combination carrying anything of a person's is never unbound:
    /// unbinding one would silence, say, Omarchy's SUPER+ESCAPE system menu
    /// for as long as srava ran.
    #[test]
    fn a_persons_own_bind_is_never_unbound() {
        let running = [
            bind(64, "ESCAPE", "", "omarchy-menu system"),
            bind(4, "SHIFT_L", "", "their-own-thing"),
            bind(4, "SHIFT_L", "", "dev.srava.shell:written"),
            bind(0, "catchall", "their-mode", "their-catchall"),
        ];
        let plan = bind_plan(&defaults(), &running);
        assert!(
            !plan
                .iter()
                .any(|step| matches!(step, Step::Keyword("unbind", value)
                if ["SUPER, ESCAPE", "CTRL, SHIFT_L", ", catchall"].contains(&value.as_str()))),
            "{plan:?}"
        );
        assert!(plan.contains(&Step::Shared("CTRL, SHIFT_L".into())));
        assert!(plan.contains(&Step::Shared(", catchall".into())));
        assert!(
            !plan.contains(&keyword(
                "bindn",
                "CTRL, SHIFT_L, global, dev.srava.shell:written"
            )),
            "srava's own is already there beside theirs"
        );
        assert!(plan.contains(&keyword(
            "bindin",
            ", catchall, global, dev.srava.shell:cancel"
        )));
    }

    #[test]
    fn a_chord_pair_is_bound_in_both_orders() {
        let wanted = wanted("super+alt", "ctrl+shift").expect("pairs");
        let combos: Vec<&str> = wanted.iter().map(|w| w.combination.as_str()).collect();
        assert_eq!(
            combos,
            [
                "ALT, SUPER_L",
                "SUPER, ALT_L",
                "CTRL, SHIFT_L",
                "SHIFT, CTRL_L",
                ", catchall"
            ]
        );
        assert_eq!(wanted[1].modmask, SUPER);
    }

    #[test]
    fn a_chord_that_is_not_two_modifiers_is_refused() {
        for chord in ["ctrl", "ctrl+ctrl", "ctrl+alt+shift", "fn+alt", "", "ctrl+"] {
            assert!(wanted(chord, "ctrl+shift").is_err(), "{chord:?}");
            assert!(wanted("ctrl+alt", chord).is_err(), "{chord:?}");
        }
    }

    #[test]
    fn a_restart_with_new_chords_unbinds_every_old_bind_of_sravas() {
        let running = [
            bind(CTRL, "ALT_L", "", "dev.srava.shell:spoken"),
            bind(ALT, "CTRL_L", "", "dev.srava.shell:spoken"),
        ];
        let plan = bind_plan(&wanted("super+alt", "ctrl+shift").expect("pairs"), &running);
        assert!(
            plan.contains(&keyword("unbind", "CTRL, ALT_L"))
                && plan.contains(&keyword("unbind", "ALT, CTRL_L"))
        );
        assert!(plan.contains(&keyword(
            "bindn",
            "ALT, SUPER_L, global, dev.srava.shell:spoken"
        )));
    }

    #[test]
    fn a_stale_bind_shared_with_a_person_is_left_alone() {
        let running = [
            bind(CTRL, "ALT_L", "", "dev.srava.shell:spoken"),
            bind(CTRL, "ALT_L", "", "their-own-thing"),
        ];
        let plan = bind_plan(&wanted("super+alt", "ctrl+shift").expect("pairs"), &running);
        assert!(
            !plan.contains(&keyword("unbind", "CTRL, ALT_L")),
            "{plan:?}"
        );
    }

    #[test]
    fn a_stopped_portal_session_reports_nothing_more() {
        assert_eq!(session_ended(Ok(()), true), None);
        assert_eq!(session_ended(Err(ashpd::Error::NoResponse), true), None);
        assert_eq!(session_ended(Ok(()), false), Some(Press::Lost));
    }

    /// The cancel's submap is entered on a press and left on a
    /// release or a cancel, so a person's own binds are held off no longer
    /// than the chord is.
    #[test]
    fn the_held_submap_is_entered_on_a_press_and_left_when_it_ends() {
        assert_eq!(submap_after(&Press::Down(Source::Spoken, PTR)), Some(HELD));
        assert_eq!(submap_after(&Press::Down(Source::Written, PTR)), Some(HELD));
        assert_eq!(submap_after(&Press::Up), Some("reset"));
        assert_eq!(submap_after(&Press::Cancel), Some("reset"));
        assert_eq!(
            submap_after(&Press::Lost),
            None,
            "never out of a person's own submap"
        );
    }

    #[test]
    fn shortcut_ids_round_trip_through_their_bare_string() {
        for id in [ShortcutId::Spoken, ShortcutId::Written, ShortcutId::Cancel] {
            assert_eq!(ShortcutId::parse(id.as_str()), Some(id));
        }
        assert_eq!(
            ShortcutId::parse("srava:spoken"),
            None,
            "never the app-id-prefixed form"
        );
        assert_eq!(ShortcutId::parse("unknown"), None);
    }

    #[test]
    fn a_watch_right_after_a_stop_never_leaves_the_old_thread_polling() {
        use srava_prompt_builder::Pointer as _;

        let pointer = HyprlandPointer::new();
        pointer.watch(Arc::new(|_| {}));
        let first = Arc::clone(&pointer.stop.lock().unwrap_or_else(PoisonError::into_inner));
        pointer.stop();
        pointer.watch(Arc::new(|_| {}));
        assert!(
            first.load(Ordering::SeqCst),
            "the first thread was told to stop"
        );
        pointer.stop();
    }

    /// srava's binds for `ctrl+alt` and `ctrl+shift`, as Hyprland lists them.
    fn running_defaults() -> Vec<Bind> {
        vec![
            bind(4, "ALT_L", "", "dev.srava.shell:spoken"),
            bind(8, "CTRL_L", "", "dev.srava.shell:spoken"),
            bind(4, "SHIFT_L", "", "dev.srava.shell:written"),
            bind(1, "CTRL_L", "", "dev.srava.shell:written"),
            bind(0, "catchall", "srava-held", "dev.srava.shell:cancel"),
        ]
    }

    /// The old binds are unbound first, so a call failing after that has
    /// left neither chord bound unless the old one is put back.
    #[test]
    fn a_chord_change_that_fails_part_way_binds_the_previous_chords_again() {
        let registered = Mutex::new(Some(("ctrl+alt".to_owned(), "ctrl+shift".to_owned())));
        let calls = std::cell::RefCell::new(Vec::<(String, String)>::new());
        let mut failed = false;

        let outcome = register_through(
            &registered,
            "ctrl+super",
            "alt+super",
            || Ok(running_defaults()),
            |name, value| {
                if name == "bindn" && value.contains("SUPER") && !failed {
                    failed = true;
                    return Err(ipc::IpcError::Failed("no such key".into()));
                }
                calls.borrow_mut().push((name.to_owned(), value.to_owned()));
                Ok(())
            },
        );

        assert!(outcome.is_err(), "the change is told as failed");
        let calls = calls.into_inner();
        let put_back = calls
            .iter()
            .filter(|(name, value)| {
                name == "bindn" && value == "CTRL, ALT_L, global, dev.srava.shell:spoken"
            })
            .count();
        assert_eq!(put_back, 1, "the previous spoken chord was bound again");
        assert_eq!(
            *registered.lock().unwrap_or_else(PoisonError::into_inner),
            Some(("ctrl+alt".to_owned(), "ctrl+shift".to_owned())),
            "the chords running are still the previous ones"
        );
    }

    #[test]
    fn a_chord_change_that_succeeds_is_the_one_put_back_next_time() {
        let registered = Mutex::new(None);
        let outcome = register_through(
            &registered,
            "ctrl+super",
            "alt+super",
            || Ok(Vec::new()),
            |_, _| Ok(()),
        );
        assert!(outcome.is_ok());
        assert_eq!(
            *registered.lock().unwrap_or_else(PoisonError::into_inner),
            Some(("ctrl+super".to_owned(), "alt+super".to_owned()))
        );
    }

    /// The flag `stop` sets is the one the session's loop reads, and the
    /// loop leaves on it even when the portal has nothing to say: a session
    /// the portal keeps open would otherwise outlive the chord.
    #[test]
    fn stopping_the_chord_ends_the_loop_that_is_watching_the_portal() {
        let chord = HyprlandChord::new();
        let flag = Arc::clone(&chord.stop.lock().unwrap_or_else(PoisonError::into_inner));
        assert!(!flag.load(Ordering::SeqCst));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("a runtime");
        let quiet = futures_util::stream::pending::<String>;
        let gate = Gate::default();
        let emit: Emit<Press> = Arc::new(|_| {});
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            chord.stop();
        });
        let ended = runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(5),
                pump(quiet(), quiet(), &gate, &emit, &flag),
            )
            .await
        });
        stopper.join().expect("the stopper ran");
        assert!(
            ended.is_ok(),
            "the loop kept watching after the chord was stopped"
        );
    }
}
