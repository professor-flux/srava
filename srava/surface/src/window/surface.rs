//! A pre-warmed window, and the one way to reach it.
//!
//! **Pre-warming is not an optimisation.** A hidden window costs 103–272 ms to
//! build and is then shown in microseconds. The overlay must appear
//! inside the span of a keypress, so that cost is paid at boot, where nothing
//! is waiting, and never again.
//!
//! Showing, hiding and sending go through Tauri, which takes them to the main
//! thread itself. Everything that touches the `NSWindow` directly goes through
//! `on_ns_window`, because `AppKit` admits no other thread and a background
//! thread that touches an `NSWindow` aborts the process rather than returning
//! an error.
//!
//! A card's motion is decided inside that same main-thread task, never before
//! it is queued: two threads asking for motions at once would otherwise
//! decide in one order and move the window in the other (`window::motion`).

use std::sync::{Arc, Mutex, PoisonError};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use tauri::{WebviewWindow, Wry};
// `debug` reports what `realise` made of a window, and how a card moved.
#[cfg(any(target_os = "macos", target_os = "linux"))]
use tracing::debug;
use tracing::warn;

use crate::window::motion::{Motion, Size};

/// A window that exists, is hidden, and has had its properties applied.
#[derive(Debug, Clone)]
pub(crate) struct Surface {
    window: WebviewWindow<Wry>,
    /// What this surface is, set by `realise`.
    ///
    /// Kept so a second `realise` can be refused: dressing a window twice
    /// puts a second material under its page.
    #[cfg(target_os = "macos")]
    kind: Arc<Mutex<Option<crate::platform::appkit::Kind>>>,
    /// Where the pointer was when this surface last appeared, in `AppKit`'s
    /// screen points. The listening panel hangs from it until it next
    /// appears, so it does not chase the pointer while a person reads it.
    /// On Linux, Hyprland's logical pixels, top-left.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pointer: Arc<Mutex<Option<(f64, f64)>>>,
    /// The frame this surface was last hung at, so an unchanged one is not
    /// set again.
    #[cfg(target_os = "macos")]
    placed: Arc<Mutex<Option<crate::window::place::Rect>>>,
    /// Where a card is in its drop or lift: a lift that ends after a newer
    /// drop began leaves the card up, and a card on its way out is handed
    /// nothing. On macOS, read and moved only on the main thread, in
    /// the task that moves the window.
    motion: Arc<Mutex<Motion>>,
    /// The screen a card was last dropped onto, as its frame and visible
    /// frame. Its resizes and its lift are measured against it, not against
    /// whichever screen the window happens to overlap most mid-motion.
    #[cfg(target_os = "macos")]
    rests_on: Arc<Mutex<Option<crate::platform::appkit::Screen>>>,
    /// When the card last began to drop, for the diagnostics: how long after
    /// it each of its motions happened.
    #[cfg(target_os = "macos")]
    dropped_at: Arc<Mutex<Option<Instant>>>,
    /// Where the card was last sent to stop — at rest, or peeking — so a
    /// resize keeps it there.
    #[cfg(target_os = "macos")]
    stop: Arc<Mutex<crate::window::place::Stop>>,
}

/// Milliseconds since the card last began to drop, for a log line.
#[cfg(target_os = "macos")]
fn since(dropped_at: &Mutex<Option<Instant>>) -> Option<u128> {
    dropped_at
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .map(|at| at.elapsed().as_millis())
}

impl Surface {
    /// Wraps a window that Tauri has already built.
    ///
    /// The properties are applied by `realise`, not here: at construction the
    /// event loop may not have run, and a window given its properties then
    /// is `0x0` and paints nothing.
    pub(crate) fn new(window: WebviewWindow<Wry>) -> Self {
        Self {
            window,
            #[cfg(target_os = "macos")]
            kind: Arc::new(Mutex::new(None)),
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            pointer: Arc::new(Mutex::new(None)),
            #[cfg(target_os = "macos")]
            placed: Arc::new(Mutex::new(None)),
            motion: Arc::new(Mutex::new(Motion::default())),
            #[cfg(target_os = "macos")]
            rests_on: Arc::new(Mutex::new(None)),
            #[cfg(target_os = "macos")]
            dropped_at: Arc::new(Mutex::new(None)),
            #[cfg(target_os = "macos")]
            stop: Arc::new(Mutex::new(crate::window::place::Stop::default())),
        }
    }

    /// What this surface was realised as, for a log line.
    #[cfg(target_os = "macos")]
    fn kind(&self) -> Option<crate::platform::appkit::Kind> {
        *self.kind.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `apply` against the `NSWindow` behind this window, on the main
    /// thread — the one place a native window is reached
    /// (`surface/docs/conventions.md`, The windows).
    #[cfg(target_os = "macos")]
    #[expect(
        unsafe_code,
        reason = "the one native binding: the NSWindow behind a Tauri window"
    )]
    fn on_ns_window(
        &self,
        apply: impl FnOnce(&objc2_app_kit::NSWindow, objc2::MainThreadMarker) + Send + 'static,
    ) {
        let window = self.window.clone();
        let result = self.window.run_on_main_thread(move || {
            let Ok(handle) = window.ns_window() else {
                warn!("this window has no NSWindow; nothing was applied to it");
                return;
            };
            // SAFETY: `ns_window()` returns a pointer to the `NSWindow` that
            // backs this window, valid for the window's lifetime, and this
            // runs on the main thread with the window alive.
            let ns: &objc2_app_kit::NSWindow = unsafe { &*handle.cast() };
            // The closure runs on the main thread by construction, which is
            // what `run_on_main_thread` is for; the marker is the proof
            // AppKit's own bindings ask for.
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                warn!("not on the main thread; nothing was applied to the window");
                return;
            };
            apply(ns, mtm);
        });
        if let Err(e) = result {
            warn!(error = %e, "could not reach the main thread to reach a window");
        }
    }

    /// Runs `apply` against this surface's Hyprland client address, on
    /// srava's Hyprland thread (`platform::hyprland::later`) — the sibling
    /// of `on_ns_window`, reached by IPC lookup off this surface's distinct
    /// title (`surface/src/surfaces/*/mod.rs`'s `Spec`s) since Hyprland
    /// hands back no window handle at all.
    ///
    /// `None` when the window is not mapped within the wait — hidden again
    /// first, or never shown — so every caller is best-effort, the same as
    /// every fallible call in `appkit.rs`. Queued, never waited for here:
    /// the caller is often the main thread, and the window it has just
    /// shown is mapped only once that thread runs again.
    #[cfg(target_os = "linux")]
    fn on_hyprland_window(&self, apply: impl FnOnce(Option<&str>) + Send + 'static) {
        let window = self.window.clone();
        crate::platform::hyprland::later(move || {
            let address = window
                .title()
                .ok()
                .and_then(|title| crate::platform::hyprland::mapped_address(&title));
            apply(address.as_deref());
        });
    }

    /// Puts the window, mapped by Hyprland's window rule at `platform::hyprland::PARKED`
    /// (`platform::hyprland::window_rule_command`), at the middle of the
    /// pointer's screen at `size`, and gives it the keyboard.
    ///
    /// For a window that is a place a person goes to and not a card that
    /// hangs from the top: the settings window.
    #[cfg(target_os = "linux")]
    pub(crate) fn centre_on_hyprland(&self, size: Size) {
        self.on_hyprland_window(move |address| {
            let Some(address) = address else {
                warn!("this window was never mapped; it stays where it was");
                return;
            };
            let Some(visible) = crate::platform::hyprland::pointer()
                .and_then(crate::platform::hyprland::visible_under)
            else {
                warn!("the pointer's screen could not be read; this window stays where it is");
                return;
            };
            let (width, height) = (size.0.min(visible.width), size.1.min(visible.height));
            let at = crate::window::place::Rect::new(
                visible.x + (visible.width - width) / 2.0,
                visible.y + (visible.height - height) / 2.0,
                width,
                height,
            );
            crate::platform::hyprland::set_frame(address, at);
            crate::platform::hyprland::give_keyboard(address);
        });
    }

    /// Covers the pointer's screen entirely, on the main thread.
    ///
    /// On the main thread for the same reason `realise` is: a window built
    /// inside `setup` is not realised yet, and `AppKit` declines a frame set on
    /// one without saying so — `set_position` and `set_size` called there
    /// return `Ok` and change nothing, leaving the overlay at the toolkit's
    /// default size, most of the screen uncovered and a crop of the capture
    /// where the whole of it belongs.
    #[cfg(target_os = "macos")]
    pub(crate) fn cover(&self) {
        self.on_ns_window(crate::platform::appkit::cover);
    }

    /// Covers `frame`, in the desktop's top-left convention, on the main
    /// thread. Queued ahead of anything asked of the window after it.
    #[cfg(target_os = "macos")]
    pub(crate) fn cover_desktop(&self, frame: (f64, f64, f64, f64)) {
        self.on_ns_window(move |ns, mtm| crate::platform::appkit::cover_desktop(ns, frame, mtm));
    }

    /// Covers `frame` — no main-thread marshalling needed: `hyprctl` is a
    /// subprocess, not a native handle bound to one thread.
    #[cfg(target_os = "linux")]
    pub(crate) fn cover_desktop(&self, frame: (f64, f64, f64, f64)) {
        self.on_hyprland_window(move |address| {
            if let Some(address) = address {
                crate::platform::hyprland::cover_desktop(address, frame);
            } else {
                warn!("the overlay was never mapped; it stays where it was");
            }
        });
    }

    /// Makes this surface pass every click through to whatever is behind
    /// it — the overlay's own requirement (`surface/docs/design.md` §3);
    /// the other four surfaces take the pointer themselves. On macOS this
    /// is instead decided inside `realise`, per-`Kind`
    /// (`platform::appkit::Kind::ignores_mouse`), so no equivalent method
    /// exists there.
    ///
    /// Safe to call once, at boot, before this surface is ever shown:
    /// `platform::hyprland::click_through_once_realized` defers the actual
    /// GTK call to the window's own `realize` signal rather than requiring
    /// the caller to know when the window is truly real.
    ///
    /// A surface clicks pass through never takes focus either
    /// (`platform::hyprland::never_focus`): focus follows the pointer on
    /// Hyprland, and would otherwise land on it — confirmed live: the
    /// overlay held the keyboard for as long as a chord was held.
    #[cfg(target_os = "linux")]
    pub(crate) fn click_through(&self, pass_through: bool) {
        crate::platform::hyprland::click_through_once_realized(&self.window, pass_through);
        if pass_through && let Ok(title) = self.window.title() {
            crate::platform::hyprland::never_focus(&title);
        }
    }

    /// Applies the platform's window properties, on the main thread.
    ///
    /// Once, after the event loop is running. Doing it earlier is the mistake
    /// that leaves a `0x0` window that paints nothing; doing it twice is refused,
    /// because dressing a window again puts a second material under the page
    /// and a second corner on it.
    #[cfg(target_os = "macos")]
    pub(crate) fn realise(&self, kind: crate::platform::appkit::Kind) {
        {
            let mut held = self.kind.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(already) = *held {
                warn!(
                    ?already,
                    ?kind,
                    "a surface was realised twice; the second is refused"
                );
                return;
            }
            *held = Some(kind);
        }
        self.on_ns_window(move |ns, mtm| {
            crate::platform::appkit::apply(ns, kind, mtm);

            // Read back rather than assumed. Every property here is one
            // AppKit can decline without saying so, and the window's own
            // class is one of them — so what took is recorded,
            // and a surface that did not become what it was asked to become
            // says so once, at boot, rather than at the moment somebody
            // presses Escape and nothing happens.
            let realised = crate::platform::appkit::realised(ns);
            if realised.is_as_asked(kind) {
                debug!(?kind, ?realised, "a surface is what it was asked to be");
            } else {
                warn!(?kind, ?realised, "a surface is not what it was asked to be");
            }

            // Only a surface that takes the keyboard may hold it. This names
            // the failure if another does, because the symptom — an
            // insertion point that moves when a mark is drawn — looks
            // nothing like a window property.
            crate::platform::appkit::warn_if_key(ns, kind);
        });
    }

    /// Shows the window. Warm: the window already exists.
    ///
    /// Never takes the keyboard: a card that must hold it is put up by
    /// `drop_card`, which asks for it.
    pub(crate) fn show(&self) {
        if let Err(e) = self.window.show() {
            warn!(error = %e, "a surface could not be shown");
        }
    }

    /// Hides it. Never closed — closing throws away the 103–272 ms.
    ///
    /// On Linux, parked off screen rather than unmapped
    /// (`platform::hyprland::PARKED`), so it comes back in one move. Not
    /// waited for: a window not mapped yet maps parked anyway.
    pub(crate) fn hide(&self) {
        #[cfg(not(target_os = "linux"))]
        if let Err(e) = self.window.hide() {
            warn!(error = %e, "a surface could not be hidden");
        }
        #[cfg(target_os = "linux")]
        {
            let window = self.window.clone();
            crate::platform::hyprland::later(move || {
                let Ok(title) = window.title() else {
                    return;
                };
                if let Some(address) = crate::platform::hyprland::address_of(&title) {
                    crate::platform::hyprland::park(&address, &title);
                    debug!(title, "parked");
                }
            });
        }
    }

    /// Remembers where the pointer is now, as the place this surface hangs
    /// from until it next appears.
    ///
    /// Queued on the main thread ahead of the draw that follows it, so a
    /// placement never reads a pointer from before this gesture.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux")),
        expect(clippy::unused_self, reason = "no surface is drawn here")
    )]
    pub(crate) fn remember_pointer(&self) {
        #[cfg(target_os = "macos")]
        {
            let pointer = Arc::clone(&self.pointer);
            self.on_ns_window(move |_, _| {
                *pointer.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(crate::platform::appkit::pointer());
            });
        }
        #[cfg(target_os = "linux")]
        {
            let pointer = Arc::clone(&self.pointer);
            crate::platform::hyprland::later(move || {
                *pointer.lock().unwrap_or_else(PoisonError::into_inner) =
                    crate::platform::hyprland::pointer();
            });
        }
    }

    /// Hangs the window from the remembered pointer at `size`, bringing it
    /// forward when it is `appear`ing.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux")),
        expect(clippy::unused_self, reason = "no surface is drawn here")
    )]
    pub(crate) fn hang_from_pointer(&self, size: (f64, f64), appear: bool) {
        #[cfg(target_os = "macos")]
        {
            let pointer = Arc::clone(&self.pointer);
            let placed = Arc::clone(&self.placed);
            self.on_ns_window(move |ns, mtm| {
                let Some(at) = *pointer.lock().unwrap_or_else(PoisonError::into_inner) else {
                    warn!(
                        "a surface was placed before the pointer was read; it stays where it was"
                    );
                    return;
                };
                let mut placed = placed.lock().unwrap_or_else(PoisonError::into_inner);
                crate::platform::appkit::hang(ns, at, size, appear, &mut placed, mtm);
            });
        }
        #[cfg(target_os = "linux")]
        {
            if appear {
                self.show();
            }
            let pointer = Arc::clone(&self.pointer);
            self.on_hyprland_window(move |address| {
                let Some(address) = address else {
                    warn!("the listening panel was never mapped; it stays where it was");
                    return;
                };
                let Some(at) = *pointer.lock().unwrap_or_else(PoisonError::into_inner) else {
                    warn!(
                        "a surface was placed before the pointer was read; it stays where it was"
                    );
                    return;
                };
                let Some(visible) = crate::platform::hyprland::visible_under(at) else {
                    warn!("the pointer is on no monitor; the listening panel stays where it was");
                    return;
                };
                crate::platform::hyprland::set_frame(
                    address,
                    crate::window::place::hud_top_left(at, size, visible),
                );
            });
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let _ = (size, appear);
    }

    /// Drops this card onto the pointer's screen at `size`, taking the
    /// keyboard if `keyboard` — from wherever it is, a lift still in flight
    /// included.
    ///
    /// No lock is held across `AppKit`: taking the keyboard can hand another
    /// window's focus event to a handler that moves a card of its own.
    pub(crate) fn drop_card(&self, size: Size, keyboard: bool) {
        self.fall(size, keyboard, crate::window::place::Stop::Rest);
    }

    /// Drops this card only as far as its lip under the notch, taking
    /// neither the keyboard nor a click (`place::Stop::Peek`).
    pub(crate) fn peek_card(&self, size: Size) {
        self.fall(size, false, crate::window::place::Stop::Peek);
    }

    fn fall(&self, size: Size, keyboard: bool, stop: crate::window::place::Stop) {
        #[cfg(target_os = "macos")]
        {
            let kind = self.kind();
            let held = Arc::clone(&self.stop);
            let motion = Arc::clone(&self.motion);
            let rests_on = Arc::clone(&self.rests_on);
            let dropped_at = Arc::clone(&self.dropped_at);
            self.on_ns_window(move |ns, mtm| {
                let epoch = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .dropping(size);
                *held.lock().unwrap_or_else(PoisonError::into_inner) = stop;
                *dropped_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                let landed = {
                    let motion = Arc::clone(&motion);
                    let dropped_at = Arc::clone(&dropped_at);
                    move || {
                        let (current, resting) = {
                            let mut motion = motion.lock().unwrap_or_else(PoisonError::into_inner);
                            let current = motion.is_current(epoch);
                            motion.landed(epoch);
                            (current, motion.is_resting())
                        };
                        debug!(
                            ?kind,
                            %epoch,
                            current,
                            resting,
                            ms = since(&dropped_at),
                            "landed"
                        );
                    }
                };
                let Some(dropped) =
                    crate::platform::appkit::drop_card(ns, size, keyboard, stop, landed, mtm)
                else {
                    return;
                };
                *rests_on.lock().unwrap_or_else(PoisonError::into_inner) = Some(dropped.screen);
                debug!(
                    ?kind,
                    %epoch,
                    lifted = ?dropped.lifted,
                    resting = ?dropped.resting,
                    "drop start"
                );
            });
            // Where the card is a tenth of a second in: part way down, if it
            // is dropping. Only when someone is reading the diagnostics.
            if tracing::enabled!(tracing::Level::DEBUG) {
                let surface = self.clone();
                let sampled = std::thread::Builder::new()
                    .name("srava-drop-sample".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(100));
                        surface.on_ns_window(move |ns, _| {
                            debug!(
                                ?kind,
                                y = crate::platform::appkit::frame_y(ns),
                                "frame@+100ms"
                            );
                        });
                    });
                if let Err(e) = sampled {
                    debug!(error = %e, "the drop's frame was not sampled");
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            let _ = stop;
            self.fall_on_hyprland(size, keyboard);
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (keyboard, stop);
            let epoch = self.motion().dropping(size);
            if let Err(e) = self
                .window
                .set_size(tauri::LogicalSize::new(size.0, size.1))
            {
                warn!(error = %e, "a card could not be resized");
            }
            self.show();
            self.motion().landed(epoch);
        }
    }

    /// `fall` under Hyprland: shown parked, then placed on the pointer's
    /// screen in one move.
    #[cfg(target_os = "linux")]
    fn fall_on_hyprland(&self, size: Size, keyboard: bool) {
        let epoch = self.motion().dropping(size);
        self.show();
        let motion = Arc::clone(&self.motion);
        self.on_hyprland_window(move |address| {
            if let Some(address) = address {
                // On the pointer's screen, as macOS drops it.
                if let Some(visible) = crate::platform::hyprland::pointer()
                    .and_then(crate::platform::hyprland::visible_under)
                {
                    let at = crate::window::place::card_top_left(size, visible);
                    crate::platform::hyprland::set_frame(address, at);
                    debug!(?at, keyboard, "dropped");
                } else {
                    warn!("the pointer's screen could not be read; this card stays hidden");
                }
                if keyboard {
                    crate::platform::hyprland::give_keyboard(address);
                }
            } else {
                warn!("this card was never mapped; it stays where it was");
            }
            motion
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .landed(epoch);
        });
    }

    /// Brings a peeking card the rest of the way down, taking the pointer and
    /// the keyboard.
    pub(crate) fn settle_card(&self, size: Size) {
        #[cfg(target_os = "macos")]
        {
            let motion = Arc::clone(&self.motion);
            let rests_on = Arc::clone(&self.rests_on);
            let held = Arc::clone(&self.stop);
            self.on_ns_window(move |ns, mtm| {
                let epoch = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .dropping(size);
                *held.lock().unwrap_or_else(PoisonError::into_inner) =
                    crate::window::place::Stop::Rest;
                let landed = move || {
                    motion
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .landed(epoch);
                };
                let rests_on = *rests_on.lock().unwrap_or_else(PoisonError::into_inner);
                crate::platform::appkit::settle_card(ns, size, landed, rests_on, mtm);
            });
        }
        #[cfg(not(target_os = "macos"))]
        self.drop_card(size, true);
    }

    /// Reads, on the main thread, where the pointer is and the notch strip
    /// of the screen it is on widened to `width` (`place::notch`), and hands
    /// both to `read`. Nothing is handed on when no screen is found.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "no surface is drawn off macOS")
    )]
    pub(crate) fn read_notch(
        &self,
        width: f64,
        read: impl FnOnce((f64, f64), crate::window::place::Rect) + Send + 'static,
    ) {
        #[cfg(target_os = "macos")]
        self.on_ns_window(move |_, mtm| {
            let pointer = crate::platform::appkit::pointer();
            if let Some(zone) = crate::platform::appkit::notch_under(pointer, width, mtm) {
                read(pointer, zone);
            }
        });
        #[cfg(not(target_os = "macos"))]
        let _ = (width, read);
    }

    /// Reads, on the main thread, where the pointer is, and takes it over
    /// the centred strip of this window `reach` wide (`take_pointer_within`)
    /// — for a window whose pointer is watched by nothing else.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "no surface is drawn off macOS")
    )]
    pub(crate) fn take_pointer_over(&self, reach: f64) {
        #[cfg(target_os = "macos")]
        self.on_ns_window(move |ns, _| {
            let pointer = crate::platform::appkit::pointer();
            crate::platform::appkit::take_pointer_within(ns, pointer, reach);
        });
        #[cfg(not(target_os = "macos"))]
        let _ = reach;
    }

    /// Takes the pointer over the centred strip of this window `reach` wide
    /// and lets it through everywhere else (`place::within`), for a window
    /// drawn narrower than it is.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "no surface is drawn off macOS")
    )]
    pub(crate) fn take_pointer_within(&self, pointer: (f64, f64), reach: f64) {
        #[cfg(target_os = "macos")]
        self.on_ns_window(move |ns, _| {
            crate::platform::appkit::take_pointer_within(ns, pointer, reach);
        });
        #[cfg(not(target_os = "macos"))]
        let _ = (pointer, reach);
    }

    /// Takes the pointer over the centred strip `reach` wide of this window,
    /// at `size`, above its shadow's room (`place::input_region`), and lets
    /// it through everywhere else — for a window holding a painted panel,
    /// each time its size or its panel's reach is decided.
    ///
    /// Linux only: macOS reads the pointer instead (`take_pointer_within`).
    #[cfg_attr(
        not(target_os = "linux"),
        expect(clippy::unused_self, reason = "only Linux shapes a window's input")
    )]
    pub(crate) fn take_pointer_only_within(&self, size: Size, reach: f64) {
        #[cfg(target_os = "linux")]
        crate::platform::hyprland::take_pointer_only(
            &self.window,
            crate::window::place::input_region(size, reach),
        );
        #[cfg(not(target_os = "linux"))]
        let _ = (size, reach);
    }

    /// Gives this card the keyboard if it is up — when the card that held
    /// it has gone, or no longer outranks it. Never to a card on its way
    /// out, or one still waiting to appear.
    ///
    /// Key and nothing more: the card is not brought forward, and srava is
    /// not activated, so the application behind stays frontmost.
    /// Tauri's `set_focus` would activate it.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux")),
        expect(clippy::unused_self, reason = "no surface is drawn here")
    )]
    pub(crate) fn return_keyboard(&self) {
        #[cfg(target_os = "macos")]
        {
            let motion = Arc::clone(&self.motion);
            self.on_ns_window(move |ns, _| {
                let up = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_up();
                if up {
                    crate::platform::appkit::give_keyboard(ns);
                }
            });
        }
        #[cfg(target_os = "linux")]
        {
            if self.motion().is_up() {
                self.on_hyprland_window(|address| {
                    if let Some(address) = address {
                        crate::platform::hyprland::give_keyboard(address);
                    }
                });
            }
        }
    }

    /// Calls `clicked` for every click in another application, for the life
    /// of the process.
    ///
    /// Nothing off macOS. Under Hyprland no click in another application
    /// is seen, only where the keyboard went, and with focus following the
    /// pointer a move of the mouse moves it: a watch on focus would close
    /// a panel as the pointer left it (`surface/docs/design.md` §3, The
    /// sessions panel).
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "no click elsewhere is seen off macOS")
    )]
    pub(crate) fn on_clicks_elsewhere(&self, clicked: impl Fn() + Send + 'static) {
        #[cfg(target_os = "macos")]
        self.on_ns_window(move |_, _| crate::platform::appkit::watch_clicks_elsewhere(clicked));
        #[cfg(not(target_os = "macos"))]
        drop(clicked);
    }

    /// Brings this card above the others, without the keyboard — if it is
    /// up. A card still waiting on its measurement is left down: ordered in
    /// now, it would show at its last size, and it comes to the front
    /// anyway when it appears. A card on its way out is left where it is:
    /// its motion reorders nothing.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(clippy::unused_self, reason = "no surface is drawn off macOS")
    )]
    pub(crate) fn bring_forward(&self) {
        #[cfg(target_os = "macos")]
        {
            let motion = Arc::clone(&self.motion);
            self.on_ns_window(move |ns, _| {
                let up = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_up();
                if up {
                    crate::platform::appkit::bring_forward(ns);
                }
            });
        }
    }

    /// Resizes this card where it is — travelling with its drop while any
    /// frame animation is still in flight, directly once it is truly still,
    /// and not at all to the size it already has.
    pub(crate) fn resize_card(&self, size: Size) {
        #[cfg(target_os = "macos")]
        {
            use crate::window::motion::Resize;

            let kind = self.kind();
            let motion = Arc::clone(&self.motion);
            let rests_on = Arc::clone(&self.rests_on);
            let dropped_at = Arc::clone(&self.dropped_at);
            let stop = Arc::clone(&self.stop);
            self.on_ns_window(move |ns, mtm| {
                let resize = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .resizing(size);
                debug!(?kind, ?resize, ?size, ms = since(&dropped_at), "resize");
                let rests_on = *rests_on.lock().unwrap_or_else(PoisonError::into_inner);
                let settled = match resize {
                    Resize::Nothing | Resize::Unchanged => return,
                    Resize::Direct => None,
                    Resize::Travel(epoch) => Some(move || {
                        motion
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .landed(epoch);
                    }),
                };
                let stop = *stop.lock().unwrap_or_else(PoisonError::into_inner);
                crate::platform::appkit::resize_card(ns, size, stop, settled, rests_on, mtm);
            });
        }
        #[cfg(target_os = "linux")]
        {
            use crate::window::motion::Resize;

            let resize = self.motion().resizing(size);
            if matches!(resize, Resize::Nothing | Resize::Unchanged) {
                return;
            }
            let motion = Arc::clone(&self.motion);
            // After the drop's own job, which places the card first; a card
            // grows from the top edge of the screen it rests on, as it drops.
            self.on_hyprland_window(move |address| {
                if let Some(address) = address {
                    let resting = crate::platform::hyprland::top_left_of(address)
                        .and_then(crate::platform::hyprland::visible_under);
                    if let Some(visible) = resting {
                        let at = crate::window::place::card_top_left(size, visible);
                        crate::platform::hyprland::set_frame(address, at);
                    } else {
                        debug!("this card is off every screen; it is sized when it next drops");
                    }
                }
                if let Resize::Travel(epoch) = resize {
                    motion
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .landed(epoch);
                }
            });
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            use crate::window::motion::Resize;

            let resize = self.motion().resizing(size);
            if matches!(resize, Resize::Nothing | Resize::Unchanged) {
                return;
            }
            if let Err(e) = self
                .window
                .set_size(tauri::LogicalSize::new(size.0, size.1))
            {
                warn!(error = %e, "a card could not be resized");
            }
            if let Resize::Travel(epoch) = resize {
                self.motion().landed(epoch);
            }
        }
    }

    /// Lifts this card off the screen. Gone at once, as far as anything
    /// else is concerned; off screen once the lift ends, unless it was
    /// dropped again first.
    pub(crate) fn lift(&self) {
        #[cfg(target_os = "macos")]
        {
            let motion = Arc::clone(&self.motion);
            let rests_on = Arc::clone(&self.rests_on);
            self.on_ns_window(move |ns, _| {
                let Some(epoch) = motion
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .lifting()
                else {
                    return;
                };
                let still_leaving = move || {
                    motion
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .gone(epoch)
                };
                let rests_on = *rests_on.lock().unwrap_or_else(PoisonError::into_inner);
                crate::platform::appkit::lift_card(ns, still_leaving, rests_on);
            });
        }
        #[cfg(not(target_os = "macos"))]
        {
            let Some(epoch) = self.motion().lifting() else {
                return;
            };
            if self.motion().gone(epoch) {
                self.hide();
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn motion(&self) -> std::sync::MutexGuard<'_, Motion> {
        self.motion.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Evaluates `script` in this window's own webview — the one way a page
    /// is told anything (`bridge::page`). `kind` is what the log line
    /// carries, never the script, which holds what the page is told.
    ///
    /// Fire and forget, in both directions: `show` returns nothing, so a
    /// surface that could report a rendering failure would let one re-enter
    /// the state machines. A failure here goes to the diagnostics and no
    /// further.
    pub(crate) fn evaluate(&self, script: &str, kind: &'static str) {
        if let Err(e) = self.window.eval(script) {
            warn!(error = %e, kind, "a surface could not be told what to draw");
        }
    }

    pub(crate) fn window(&self) -> &WebviewWindow<Wry> {
        &self.window
    }
}
