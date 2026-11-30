//! The window properties every surface needs, applied where they take.
//!
//! Two rules govern everything in this file, and both were learned the
//! expensive way:
//!
//! - **A window is not real until the event loop has run.** Applying these in
//!   Tauri's setup hook produces a window with bounds `0x0` that appears in no
//!   window list and paints nothing — indistinguishable from Linux, where a
//!   webview paints nothing at all, and it is not that failure. It is this
//!   mistake.
//! - **`AppKit` admits only the main thread.** A background thread that touches
//!   an `NSWindow` aborts the process rather than returning an error.
//!
//! `Surface::on_ns_window` is therefore the only way in, and it goes through
//! `run_on_main_thread`.
//!
//! `.nonactivatingPanel` is set by reclassifying the window as an
//! `NSPanel`. It is a style bit only `NSPanel` accepts, and a window that
//! is not one drops it in silence — so the class is changed first and the
//! bit set afterwards. What the bit buys is a surface that can hold the
//! keyboard for Escape and for a typed field while the application it was
//! in front of stays frontmost, and while the chord — a listen-only
//! session tap in another process — goes on seeing every modifier edge.
//!
//! Not the `tauri-nspanel` crate: it reclassifies without the layout check
//! below and without re-declaring `focusable`, which `tao` reads by name.
//! Not Tauri's window effects either: they round the material through an
//! undocumented selector, where `dress` rounds the view's layer directly.

#![cfg(target_os = "macos")]

use std::ffi::CString;
use std::ptr::NonNull;

use block2::{DynBlock, RcBlock};

use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{ClassType, MainThreadMarker, Message as _, msg_send, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer as _, NSAnimationContext, NSAutoresizingMaskOptions, NSEvent,
    NSEventMask, NSPanel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CAMediaTimingFunction;
use tracing::warn;

use crate::window::place;

/// Above every ordinary window, including a full-screen one.
///
/// 1000 is `NSScreenSaverWindowLevel`. Named as a number because the constant
/// is not exposed by the binding, and the number is what `Realised` checks
/// the window against.
const SCREEN_SAVER_LEVEL: isize = 1000;

/// The corner every card is rounded to. The material is a native view and no
/// stylesheet reaches it, so the window rounds itself.
const CARD_CORNER: f64 = 14.0;

/// The listening panel's corner. A soft edge rather
/// than a pill: a shape read as a badge asks to be read as a status, and this
/// is a small window of text being written into.
const HUD_CORNER: f64 = 2.0;

/// How long a card takes to arrive. Down is slower than up: arriving is
/// information, and the eye has to find the card and start reading.
const DROP_SECONDS: f64 = 0.34;
/// Decelerating hard at the end, so the card spends most of its time near
/// where it rests — which reads as weight rather than as a slide.
const DROP_CURVE: [f32; 4] = [0.16, 1.0, 0.3, 1.0];
/// How long the sessions panel takes to come down from a peek. It travels
/// its whole height — several times a card's — so it is given longer, on a
/// gentler ease-out: it glides the length of the way and settles softly,
/// rather than arriving in a snap and creeping the last few points.
const SETTLE_SECONDS: f64 = 0.52;
const SETTLE_CURVE: [f32; 4] = [0.22, 1.0, 0.36, 1.0];
/// How long it takes to leave. Leaving acknowledges a click already made,
/// and a slow exit after a decision reads as lag.
const LIFT_SECONDS: f64 = 0.22;
/// Accelerating away: the card is already gone.
const LIFT_CURVE: [f32; 4] = [0.4, 0.0, 1.0, 1.0];

/// Every motion is the window's, never the page's: the material is a
/// native view inside the window, and a transform on the page would
/// move the ink and leave its ground behind.
///
/// Runs `changes` as one animation of `seconds` along `curve`, calling `done`
/// once it has ended. Under Reduce Motion, `seconds` collapses to `0.0`: the
/// same frame animation, ending at once, so `landed`/`gone` and every epoch
/// in `window::motion` fire exactly as they do at full speed.
fn animate(
    seconds: f64,
    curve: [f32; 4],
    changes: impl FnOnce(),
    done: Option<&DynBlock<dyn Fn()>>,
) {
    let seconds = if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        0.0
    } else {
        seconds
    };
    NSAnimationContext::beginGrouping();
    let context = NSAnimationContext::currentContext();
    context.setDuration(seconds);
    let [x1, y1, x2, y2] = curve;
    let timing = CAMediaTimingFunction::functionWithControlPoints(x1, y1, x2, y2);
    context.setTimingFunction(Some(&*timing));
    context.setAllowsImplicitAnimation(true);
    // Before the changes: the handler belongs to the group they join.
    context.setCompletionHandler(done);
    changes();
    NSAnimationContext::endGrouping();
}

/// Moves a card to `frame` at `alpha` over `seconds` along `curve`.
fn travel(
    window: &NSWindow,
    frame: place::Rect,
    alpha: f64,
    seconds: f64,
    curve: [f32; 4],
    done: Option<&DynBlock<dyn Fn()>>,
) {
    animate(
        seconds,
        curve,
        || {
            let moving = window.animator();
            moving.setFrame_display(to_ns(frame), true);
            moving.setAlphaValue(alpha);
        },
        done,
    );
}

/// What a surface is for, which is the only thing that differs between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The overlay: a sheet the pointer is watched through, never drawn on
    /// directly. It carries no field and no Escape, so it is a panel
    /// that never becomes key.
    Overlay,
    /// The listening panel: read at a glance beside the pointer while the
    /// chord is held. Never clicked, never typed into.
    Listening,
    /// The consent card: clicked, or declined with Escape, and never typed
    /// into. It holds the keyboard for Escape while a question stands.
    Consent,
    /// The answer card: read, typed into, and taken down with its close
    /// button, Escape, or a click anywhere else. It must accept the pointer
    /// and the keyboard.
    Answer,
    /// The sessions panel: a list clicked, and dismissed with Escape. It
    /// holds the keyboard for Escape while it is up, as the consent card
    /// does, and is never typed into.
    Sessions,
}

impl Kind {
    /// Whether this surface may hold the keyboard.
    ///
    /// Only the cards may: the answer for its field and Escape, the consent
    /// card for Escape. The others have nothing a key could do.
    pub(crate) const fn takes_key(self) -> bool {
        matches!(self, Self::Consent | Self::Answer | Self::Sessions)
    }

    /// Whether clicks pass through this surface to what is under it.
    ///
    /// The listening panel's and the overlay's. The panel sits beside the
    /// pointer while a person is pointing at something, so a click it took
    /// would be a click on the thing they meant, lost. The overlay covers the
    /// whole screen while a mark is watched, and every click, drag and hover
    /// belongs to what is under it; where the pointer went is watched
    /// natively, not received here.
    pub(crate) const fn ignores_mouse(self) -> bool {
        matches!(self, Self::Listening | Self::Overlay)
    }

    /// Whether the window server draws this surface a shadow.
    ///
    /// Every surface with a material has one; it is half of how a vibrant
    /// panel separates itself from what is behind it. The sessions panel and
    /// the answer card have none: their pages draw the design system's
    /// shadow themselves, as they do on every host, and one the window
    /// server cast from those pixels would shade the shadow. The overlay has
    /// neither.
    pub(crate) const fn has_shadow(self) -> bool {
        self.material().is_some()
    }

    /// What this surface sits on, or `None` for one that sits on nothing.
    ///
    /// The overlay has no material: it covers the whole screen and a
    /// vibrant sheet over a desktop is a dimmed desktop, which is the one
    /// thing a mark overlay must not be. Nor have the sessions panel and the
    /// answer card: each page paints the design system's own panel, rounded,
    /// on the window's clear ground.
    pub(crate) const fn material(self) -> Option<NSVisualEffectMaterial> {
        match self {
            Self::Listening | Self::Consent => Some(NSVisualEffectMaterial::HUDWindow),
            Self::Overlay | Self::Sessions | Self::Answer => None,
        }
    }

    /// The corner the material is rounded to.
    const fn corner(self) -> f64 {
        match self {
            Self::Listening => HUD_CORNER,
            Self::Overlay | Self::Consent | Self::Answer | Self::Sessions => CARD_CORNER,
        }
    }

    /// The name of the `NSPanel` subclass this kind is reclassified into.
    ///
    /// One class per answer to `canBecomeKeyWindow`, which is a method and so
    /// cannot differ per instance. Registered once each, on first use.
    const fn class_name(self) -> &'static str {
        if self.takes_key() {
            "SravaKeyPanel"
        } else {
            "SravaNonKeyPanel"
        }
    }
}

/// Applies every property to a window that is already real.
pub(crate) fn apply(window: &NSWindow, kind: Kind, mtm: MainThreadMarker) {
    // First, because the style bit below is dropped in silence by anything
    // that is not an `NSPanel`, and because everything after it is set on
    // whatever this window has become.
    let reclassified = reclassify(window, kind);

    // Above everything. Without this the overlay is behind whatever was
    // frontmost, which is exactly what it must cover.
    //
    // Set after the style mask, because changing the mask puts the level back
    // to the one the new mask implies. `setFloatingPanel:` does the same and
    // is therefore never called — measured, it takes the level from 1000 to
    // 3, and a surface at level 3 is simply behind things, which looks like
    // nothing at all rather than like a property that was overwritten.
    window.setLevel(SCREEN_SAVER_LEVEL);

    // No animation of AppKit's own when a surface is ordered in or out.
    // Left at the default, a window may zoom slightly as it appears and as it
    // goes, on top of whatever motion the surface makes itself. Every motion
    // a surface makes is the window's own and deliberate: the cards
    // travel by frame, the listening panel and the overlay simply appear.
    // Nothing is left for AppKit to add.
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);

    // On every space, and beside a full-screen application rather than
    // banished behind it. `stationary` keeps it from sliding when spaces
    // change.
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );

    // The window is transparent so the material the host puts behind the
    // webview shows through; an opaque window would paint that
    // ground as a rectangle over the whole screen.
    window.setOpaque(false);
    window.setHasShadow(kind.has_shadow());

    // Stated for every kind rather than left to the default, because the
    // spike measured `ignoresMouseEvents` as settable and a surface that
    // silently swallowed every click is the same bug as one that let every
    // click through.
    window.setIgnoresMouseEvents(kind.ignores_mouse());

    // Last, because it reads the content view's bounds and the style-mask
    // change above can resize it.
    dress(window, kind, mtm);

    if !reclassified {
        warn!(
            ?kind,
            "this surface is not an NSPanel; its level and its key behaviour may not hold"
        );
    }
}

/// Makes the window a real `NSPanel` and sets `.nonactivatingPanel`.
///
/// Returns whether it worked, so the caller can say so rather than leaving a
/// surface that silently cannot be dismissed.
///
/// # Why the class is changed rather than chosen
///
/// Tauri builds its windows through `tao`, which instantiates `TaoWindow` — a
/// subclass of `NSWindow` — and neither toolkit offers a way to ask for an
/// `NSPanel` instead. So the instance is reclassified after the fact.
///
/// This is sound because of what was measured: `NSPanel` declares **no ivars
/// of its own** over `NSWindow`, and both report an instance size of 520
/// bytes. The replacement class is built under `NSPanel` and re-declares
/// `TaoWindow`'s one ivar, `focusable`, which lands at the same offset and
/// leaves the instance the same size. Nothing `tao` stored moves.
fn reclassify(window: &NSWindow, kind: Kind) -> bool {
    let Some(class) = panel_class(kind) else {
        return false;
    };

    // The measurement below, checked on every window rather than trusted from
    // the day it was taken: a `tao` that gains an ivar would otherwise hand
    // this object a class that lays it out differently, and nothing would say
    // so until memory was read in the wrong place.
    let current = window.class();
    if !same_layout(current, class) {
        warn!(
            ?kind,
            from = ?current.name(),
            "the window's class is not laid out like the panel's; it is left as it is"
        );
        return false;
    }

    // SAFETY: `same_layout` has just confirmed that `class` lays an instance
    // out exactly as this object's own class does — the same size, and
    // `focusable` at the same offset — so nothing `tao` stored moves.
    // `NSPanel` adds no storage over `NSWindow`. Called on the main thread,
    // on a live window.
    #[expect(
        unsafe_code,
        reason = "reclassifying the window is the only route to .nonactivatingPanel"
    )]
    unsafe {
        objc2::ffi::object_setClass(
            std::ptr::from_ref::<NSWindow>(window).cast_mut().cast(),
            std::ptr::from_ref::<AnyClass>(class).cast(),
        );
    }

    // Now that it is an `NSPanel`, the bit is accepted. On an `NSWindow` this
    // same call succeeds and changes nothing — the mask reads back without the
    // bit, which is the silence that is the reason the class is
    // changed first.
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);

    if !window
        .styleMask()
        .contains(NSWindowStyleMask::NonactivatingPanel)
    {
        warn!(?kind, "the nonactivating bit did not take");
        return false;
    }

    true
}

/// Whether an object of class `from` can become a `to` with nothing it
/// stores moving: the same instance size, and `focusable` at the same offset.
fn same_layout(from: &AnyClass, to: &AnyClass) -> bool {
    let focusable = |class: &AnyClass| {
        class
            .instance_variable(c"focusable")
            .map(objc2::runtime::Ivar::offset)
    };
    from.instance_size() == to.instance_size() && focusable(from) == focusable(to)
}

/// Puts the material behind whatever the webview draws.
///
/// Below the content view's existing subview, which is the webview's own.
/// Added above it, the material would be an opaque-looking slab over the
/// page. Rounded on the layer rather than in the page, because the material
/// is behind the page: a radius applied in CSS rounds the content and leaves
/// the ground it sits on square at the corners.
///
/// Best-effort, like everything else here. A surface with no material is a
/// surface drawn on the desktop rather than on a blur; it is worth a warning
/// and not worth refusing to show.
fn dress(window: &NSWindow, kind: Kind, mtm: MainThreadMarker) {
    let Some(material) = kind.material() else {
        return;
    };
    let Some(content) = window.contentView() else {
        warn!(
            ?kind,
            "this surface has no content view; it has no material"
        );
        return;
    };

    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(material);
    // Behind the window, so it blurs the desktop rather than its own
    // siblings; active, so it stays vibrant while the application is not
    // frontmost — which these surfaces never are.
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setState(NSVisualEffectState::Active);

    effect.setFrame(content.bounds());
    effect.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );

    effect.setWantsLayer(true);
    if let Some(layer) = effect.layer() {
        layer.setCornerRadius(kind.corner());
        layer.setMasksToBounds(true);
    }

    content.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, None);
}

/// The `NSPanel` subclass for a kind, registered once.
///
/// `canBecomeKeyWindow` is the whole point of the subclass. `tao`'s own class
/// answers it from an ivar it sets from Tauri's `focusable` option; here the
/// answer is a property of which surface this is, so it is a constant.
fn panel_class(kind: Kind) -> Option<&'static AnyClass> {
    extern "C" fn yes(_: &AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    extern "C" fn no(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }

    let name = CString::new(kind.class_name()).ok()?;
    if let Some(existing) = AnyClass::get(&name) {
        return Some(existing);
    }

    let mut builder = ClassBuilder::new(&name, NSPanel::class())?;

    // `tao` stores `focusable` on its own window class and reads it back by
    // name. Re-declared here so the byte it lives in stays where it was: the
    // object keeps the layout it was allocated with.
    builder.add_ivar::<Bool>(c"focusable");

    // SAFETY: both selectors are `BOOL (*)(id, SEL)` on `NSWindow`, and both
    // function pointers have exactly that shape. Passed straight to
    // `add_method` rather than through a binding, which would fix the
    // lifetime and stop them satisfying the higher-ranked bound it wants.
    #[expect(
        unsafe_code,
        reason = "overriding canBecomeKeyWindow is what the subclass exists for"
    )]
    unsafe {
        if kind.takes_key() {
            builder.add_method(sel!(canBecomeKeyWindow), yes as extern "C" fn(_, _) -> _);
        } else {
            builder.add_method(sel!(canBecomeKeyWindow), no as extern "C" fn(_, _) -> _);
        }
        // Never main. Becoming the main window is what brings an application
        // to the front, and a surface that did that would take the person out
        // of whatever they were working in — the thing `.nonactivatingPanel`
        // exists to prevent.
        builder.add_method(sel!(canBecomeMainWindow), no as extern "C" fn(_, _) -> _);
    }

    Some(builder.register())
}

/// What actually took, read back off the live window.
///
/// Every part of this is something `AppKit` can decline in silence, so none of
/// it is remembered from what was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a separate native property read back off the window, not a state"
)]
pub(crate) struct Realised {
    /// Whether the window is now an `NSPanel`.
    pub(crate) is_panel: bool,
    /// Whether `.nonactivatingPanel` is on the style mask.
    pub(crate) nonactivating: bool,
    /// What the window answers to `canBecomeKeyWindow`.
    pub(crate) can_become_key: bool,
    /// The window level, which the style mask can quietly reset.
    pub(crate) level: isize,
    /// Whether clicks pass through the window.
    pub(crate) ignores_mouse: bool,
    /// Whether `AppKit` animates the window in and out of its own accord.
    pub(crate) animates: bool,
}

impl Realised {
    /// Whether this is what the kind asked for.
    ///
    /// The level is part of it: the style-mask change resets it, and a
    /// surface that is a perfectly good panel behind everything else is
    /// still a surface nobody can see.
    pub(crate) fn is_as_asked(self, kind: Kind) -> bool {
        self.is_panel
            && self.nonactivating
            && self.can_become_key == kind.takes_key()
            && self.level == SCREEN_SAVER_LEVEL
            && self.ignores_mouse == kind.ignores_mouse()
            && !self.animates
    }
}

/// Reads back what took, for the diagnostics and for the by-hand check.
pub(crate) fn realised(window: &NSWindow) -> Realised {
    // SAFETY: `isKindOfClass:` on a live `NSWindow`, on the main thread.
    #[expect(
        unsafe_code,
        reason = "reading the class back is how the reclassification is checked"
    )]
    let is_panel: bool = unsafe { msg_send![window, isKindOfClass: NSPanel::class()] };

    Realised {
        is_panel,
        nonactivating: window
            .styleMask()
            .contains(NSWindowStyleMask::NonactivatingPanel),
        can_become_key: window.canBecomeKeyWindow(),
        level: window.level(),
        ignores_mouse: window.ignoresMouseEvents(),
        animates: window.animationBehavior() != NSWindowAnimationBehavior::None,
    }
}

/// Warns if a surface that must never hold the keyboard has taken it.
///
/// The cards may be key — that is what lets Escape reach them. No
/// other surface may: the others have nothing a key could do, and a surface
/// that takes the keyboard for nothing moves the insertion point out of
/// whatever the person was working in.
pub(crate) fn warn_if_key(window: &NSWindow, kind: Kind) {
    if !kind.takes_key() && window.isKeyWindow() {
        warn!(
            ?kind,
            "a surface that must not hold the keyboard became key"
        );
    }
}

/// Where the pointer is, in `AppKit`'s screen points.
pub(crate) fn pointer() -> (f64, f64) {
    let at = NSEvent::mouseLocation();
    (at.x, at.y)
}

pub(crate) fn from_ns(rect: NSRect) -> place::Rect {
    place::Rect::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}

pub(crate) fn to_ns(rect: place::Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(rect.x, rect.y),
        NSSize::new(rect.width, rect.height),
    )
}

/// The screen the pointer is on, as its whole frame and its visible frame.
///
/// The main screen when no screen claims the pointer, which happens for a
/// point exactly on the seam between two displays of different heights.
pub(crate) fn screen_under(
    pointer: (f64, f64),
    mtm: MainThreadMarker,
) -> Option<(place::Rect, place::Rect)> {
    let screens = NSScreen::screens(mtm);
    let under = screens
        .iter()
        .find(|screen| from_ns(screen.frame()).contains(pointer));
    let screen = under.or_else(|| NSScreen::mainScreen(mtm))?;
    Some((from_ns(screen.frame()), from_ns(screen.visibleFrame())))
}

/// Hangs the listening panel from `pointer` at `size`, and brings it forward
/// if it is appearing.
///
/// `placed` is the frame this last applied. The page reports its size after
/// every draw, several times a second while a person speaks, and most of
/// those reports change nothing — so a frame equal to the last is not set
/// again.
pub(crate) fn hang(
    window: &NSWindow,
    pointer: (f64, f64),
    size: (f64, f64),
    appear: bool,
    placed: &mut Option<place::Rect>,
    mtm: MainThreadMarker,
) {
    let Some((_, visible)) = screen_under(pointer, mtm) else {
        warn!("no screen is under the pointer; the listening panel stays where it was");
        return;
    };
    let frame = place::hud(pointer, size, visible);
    if *placed != Some(frame) {
        window.setFrame_display(to_ns(frame), true);
        *placed = Some(frame);
    }
    if appear {
        // Regardless: the application is never frontmost, and a panel that
        // waited to be would never be seen.
        window.orderFrontRegardless();
    }
}

/// Covers the pointer's screen entirely, menu bar and Dock included, because a
/// mark is drawn on what was captured and the capture is the whole display.
///
/// The frame is the screen's own, in the convention `NSScreen` reports and
/// `setFrame_display` takes, so the origin never crosses between `AppKit`'s
/// coordinates and the window server's — which is the way a window asked to
/// sit at the top edge lands 656 points above it instead.
pub(crate) fn cover(window: &NSWindow, mtm: MainThreadMarker) {
    let Some((frame, _)) = screen_under(pointer(), mtm) else {
        warn!("no screen is under the pointer; the overlay stays where it was");
        return;
    };
    window.setFrame_display(to_ns(frame), true);
}

/// Covers exactly `frame`, given in the desktop's own top-left convention.
///
/// The frame is the screen a capture was taken of, so the sheet goes up over
/// the screen the drawing converts into rather than whichever one the
/// pointer is on by the time this runs on the main thread.
pub(crate) fn cover_desktop(window: &NSWindow, frame: (f64, f64, f64, f64), mtm: MainThreadMarker) {
    // The primary display is the first screen, by `NSScreen`'s own
    // definition: the one whose corner is the origin of both conventions.
    let Some(primary) = NSScreen::screens(mtm).firstObject() else {
        warn!("no screens; the overlay stays where it was");
        return;
    };
    let frame = place::from_desktop(frame, primary.frame().size.height);
    window.setFrame_display(to_ns(frame), true);
}

/// A screen, as its whole frame and its visible frame.
pub(crate) type Screen = (place::Rect, place::Rect);

/// Where a drop began and where it will rest, on the screen it rests on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dropped {
    /// The screen it was dropped onto, which its resizes and its lift are
    /// measured against.
    pub(crate) screen: Screen,
    /// Wholly above the screen's top edge, where the drop began.
    pub(crate) lifted: place::Rect,
    /// Where it rests once the drop ends.
    pub(crate) resting: place::Rect,
}

/// Drops a card onto the pointer's screen at `size`, from above its top edge
/// to `stop`, taking the keyboard when told to — whether it may is the
/// card's class; whether it should is which card outranks which. `landed` is
/// called when the drop's frame animation ends. `None` when no screen is
/// under the pointer, and nothing moved.
///
/// A peek takes no click: what shows of it is a lip, and a click there is
/// the one that opens it, seen by the monitor for clicks elsewhere rather
/// than by whatever of the page the lip happens to show.
pub(crate) fn drop_card(
    window: &NSWindow,
    size: (f64, f64),
    keyboard: bool,
    stop: place::Stop,
    landed: impl Fn() + 'static,
    mtm: MainThreadMarker,
) -> Option<Dropped> {
    let Some((screen, visible)) = screen_under(pointer(), mtm) else {
        warn!("no screen is under the pointer; the card is not shown");
        return None;
    };
    let resting = place::stopped(size, visible, stop);
    let lifted = place::lifted(resting, screen);
    // Wholly above the top edge, so the first frame drawn is the card's own
    // top crossing the boundary and nothing pops into being. Set directly,
    // not animated: the first frame shown must already be in place.
    window.setFrame_display(to_ns(lifted), false);
    window.setAlphaValue(0.0);
    // A lift stopped taking the pointer; a card that is up takes it
    // (`Kind::ignores_mouse`), unless it only peeks.
    window.setIgnoresMouseEvents(stop == place::Stop::Peek);
    window.orderFrontRegardless();
    if keyboard {
        // Being able to become key is not being key.
        window.makeKeyWindow();
    }
    let landed = RcBlock::new(landed);
    travel(
        window,
        resting,
        1.0,
        DROP_SECONDS,
        DROP_CURVE,
        Some(&*landed),
    );
    Some(Dropped {
        screen: (screen, visible),
        lifted,
        resting,
    })
}

/// Brings a peeking card the rest of the way down to rest on the screen it
/// peeks on, taking the pointer and the keyboard. `landed` is called when
/// the frame animation ends.
///
/// The window takes its resting size at once, hung from where the lip was
/// (`place::unfurled`), and then only moves: a frame animation that also
/// resized it would lay its page out again on every frame, and a card read
/// as coming down from the top would read as a box stretching open.
pub(crate) fn settle_card(
    window: &NSWindow,
    size: (f64, f64),
    landed: impl Fn() + 'static,
    rests_on: Option<Screen>,
    mtm: MainThreadMarker,
) {
    let visible = rests_on
        .map(|(_, visible)| visible)
        .or_else(|| screen_under(pointer(), mtm).map(|(_, visible)| visible));
    let Some(visible) = visible else {
        warn!("a card is on no screen; it stays where it peeks");
        return;
    };
    let resting = place::card(size, visible);
    window.setFrame_display(
        to_ns(place::unfurled(from_ns(window.frame()), resting)),
        true,
    );
    window.setIgnoresMouseEvents(false);
    window.orderFrontRegardless();
    window.makeKeyWindow();
    let landed = RcBlock::new(landed);
    travel(
        window,
        resting,
        1.0,
        SETTLE_SECONDS,
        SETTLE_CURVE,
        Some(&*landed),
    );
}

/// The notch of the screen the pointer is on, as the strip a person reaches
/// for the sessions panel at (`place::notch`), widened to `width`.
pub(crate) fn notch_under(
    pointer: (f64, f64),
    width: f64,
    mtm: MainThreadMarker,
) -> Option<place::Rect> {
    let screens = NSScreen::screens(mtm);
    let under = screens
        .iter()
        .find(|screen| from_ns(screen.frame()).contains(pointer));
    let screen = under.or_else(|| NSScreen::mainScreen(mtm))?;
    let left = from_ns(screen.auxiliaryTopLeftArea());
    let right = from_ns(screen.auxiliaryTopRightArea());
    // Both empty on a screen with no notch.
    let sides = (left.width > 0.0 && right.width > 0.0).then_some((left, right));
    Some(place::notch(
        from_ns(screen.frame()),
        from_ns(screen.visibleFrame()),
        sides,
        width,
    ))
}

/// Takes the pointer over the centred strip of `window` `reach` wide
/// (`place::within`), and lets it through to what is beneath everywhere
/// else — the clear ground a window wider than its drawing leaves.
pub(crate) fn take_pointer_within(window: &NSWindow, pointer: (f64, f64), reach: f64) {
    let inside = place::within(from_ns(window.frame()), reach).contains(pointer);
    if window.ignoresMouseEvents() == inside {
        window.setIgnoresMouseEvents(!inside);
    }
}

/// Makes a card key if it is on screen, and nothing more: it is not brought
/// forward, and srava is not activated.
pub(crate) fn give_keyboard(window: &NSWindow) {
    if window.isVisible() {
        window.makeKeyWindow();
    }
}

/// Brings a card that is on screen above the others, without the keyboard.
pub(crate) fn bring_forward(window: &NSWindow) {
    if window.isVisible() {
        window.orderFrontRegardless();
    }
}

/// The bottom edge of a window's frame, in `AppKit`'s screen points, for the
/// diagnostics: part way down its screen while it drops.
pub(crate) fn frame_y(window: &NSWindow) -> f64 {
    window.frame().origin.y
}

/// Resizes a card that is up, keeping its top edge — or, while it peeks, its
/// lip — where it is on the screen it rests on.
///
/// `settled` is `Some` while a frame animation is still in flight: the new
/// size then travels along the drop's curve, as the latest frame animation,
/// and `settled` is called when it ends. A card at rest with nothing in
/// flight (`None`) takes the frame directly.
pub(crate) fn resize_card(
    window: &NSWindow,
    size: (f64, f64),
    stop: place::Stop,
    settled: Option<impl Fn() + 'static>,
    rests_on: Option<Screen>,
    mtm: MainThreadMarker,
) {
    let visible = rests_on
        .map(|(_, visible)| visible)
        .or_else(|| window.screen().map(|screen| from_ns(screen.visibleFrame())))
        .or_else(|| screen_under(pointer(), mtm).map(|(_, visible)| visible));
    let Some(visible) = visible else {
        warn!("a card is on no screen; it keeps its size");
        return;
    };
    let frame = to_ns(place::stopped(size, visible, stop));
    match settled {
        Some(settled) => {
            let settled = RcBlock::new(settled);
            animate(
                DROP_SECONDS,
                DROP_CURVE,
                || window.animator().setFrame_display(frame, true),
                Some(&*settled),
            );
        }
        None => window.setFrame_display(frame, true),
    }
}

/// Lifts a card back above the screen it rests on, and takes it off screen
/// once it has gone — if `still_leaving` says no drop has begun since.
///
/// Logically gone from the first frame: it stops taking the pointer at
/// once, and hands back the keyboard at once rather than holding it for the
/// length of the lift.
pub(crate) fn lift_card(
    window: &NSWindow,
    still_leaving: impl Fn() -> bool + 'static,
    rests_on: Option<Screen>,
) {
    window.setIgnoresMouseEvents(true);
    if window.isKeyWindow() {
        // Ordering a window out is the one way `AppKit` has of taking key
        // from it. Ordered back in at the back of its level, it keeps
        // leaving without the keyboard and without rising over anything —
        // the listening panel and the overlay included.
        window.orderOut(None);
        window.orderBack(None);
    }
    let screen = rests_on
        .map(|(frame, _)| frame)
        .or_else(|| window.screen().map(|screen| from_ns(screen.frame())));
    let Some(screen) = screen else {
        // On no screen: there is nothing to watch leave.
        if still_leaving() {
            window.orderOut(None);
        }
        return;
    };
    let gone = place::lifted(from_ns(window.frame()), screen);
    let leaving = window.retain();
    let done = RcBlock::new(move || {
        if still_leaving() {
            leaving.orderOut(None);
        }
    });
    travel(window, gone, 0.0, LIFT_SECONDS, LIFT_CURVE, Some(&*done));
}

/// Calls `clicked` for every mouse-down in another application, for the life
/// of the process.
///
/// A global monitor sees only other applications' events, so a click on
/// srava's own cards never reaches it, and it needs no grant for mouse
/// events. It is the primary way a click
/// outside the answer card is seen — a non-activating panel in an
/// application that is never active may not lose key on a click elsewhere,
/// so losing key is only the second.
pub(crate) fn watch_clicks_elsewhere(clicked: impl Fn() + 'static) {
    let handler = RcBlock::new(move |_event: NonNull<NSEvent>| clicked());
    let monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown,
        &handler,
    );
    if monitor.is_none() {
        warn!(
            "no monitor for clicks elsewhere; a click outside the answer only counts if it takes the keyboard"
        );
    }
    // Held for the life of the process: the answer card may rise at any
    // time, and a monitor installed per appearance would race the click that
    // dismisses it.
    std::mem::forget(monitor);
}

#[cfg(test)]
mod tests {
    use super::Kind;

    /// The window half of the overlay taking no pointer event; the page half
    /// is `Overlay.test.tsx`. A sheet
    /// with `pointer-events: none` inside a window that takes the mouse still
    /// takes every click: `AppKit` hands it to the webview, transparent or
    /// not, and the page never sees it to let it go.
    #[test]
    fn the_overlay_window_lets_every_click_through() {
        assert!(Kind::Overlay.ignores_mouse());
    }

    /// The cards are clicked, so they must not let clicks through.
    #[test]
    fn the_cards_take_the_pointer() {
        for kind in [Kind::Consent, Kind::Answer, Kind::Sessions] {
            assert!(!kind.ignores_mouse(), "{kind:?}");
        }
    }
}
