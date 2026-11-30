//! What the surfaces became, checked against a real window server.
//!
//! These are the seams a unit test cannot reach. Whether a window is an
//! `NSPanel`, whether `.nonactivatingPanel` took, and whether the level
//! survived the style-mask change are all things `AppKit` decides at runtime
//! and reports only if asked — a window's own accessors can give plausible
//! numbers for a window that does not exist, which is why what is
//! checked here is the window server's list rather than the toolkit's word.
//!
//! They need a real macOS window server, so they are skipped rather than
//! failed anywhere else. A skipped test says so on stdout; a test that
//! quietly passes for want of a platform is worse than one that is absent.
//!
//! The one property that is not checked here is the one that matters most —
//! that a surface holding the keyboard does not take the chord's modifiers.
//! It cannot be: the chord is an event tap in another process, and observing
//! it needs an Input Monitoring grant, a second process and a person pressing
//! keys. It is checked by hand (`surface/docs/design.md` §4).

#![cfg(target_os = "macos")]

/// A window server is present only in a real login session. Under `ssh`, in a
/// build container, or on a machine with no one logged in there is none, and
/// every assertion below would be about nothing.
fn has_window_server() -> bool {
    std::env::var_os("SSH_CONNECTION").is_none() && std::env::var_os("DISPLAY").is_none()
}

/// `NSPanel` adds no storage of its own over `NSWindow`.
///
/// This is the fact the whole reclassification rests on: a `TaoWindow`
/// instance can be told it is an `NSPanel` subclass because the object's
/// layout does not move. If a future macOS gives `NSPanel` an ivar, the
/// instance sizes diverge and this fails — which is the warning that the
/// route has stopped being sound, and it fails here rather than as a surface
/// that behaves strangely at run time.
#[test]
fn nspanel_adds_no_storage_over_nswindow() {
    use objc2::runtime::AnyClass;

    if !has_window_server() {
        println!("skipped: no window server in this session");
        return;
    }

    let Some(window) = AnyClass::get(c"NSWindow") else {
        println!("skipped: AppKit is not loaded in this process");
        return;
    };
    let Some(panel) = AnyClass::get(c"NSPanel") else {
        println!("skipped: AppKit is not loaded in this process");
        return;
    };

    assert_eq!(
        panel.instance_size(),
        window.instance_size(),
        "NSPanel has grown storage of its own; reclassifying a window into it \
         would move what tao stored"
    );
    assert_eq!(
        panel.superclass().map(AnyClass::name),
        Some(window.name()),
        "NSPanel is no longer a direct subclass of NSWindow"
    );
}

/// `.nonactivatingPanel` is refused, in silence, by a window that is not an
/// `NSPanel`.
///
/// Kept as a test because it is the reason the class
/// is changed rather than the bit simply set. If a future `AppKit` starts
/// honouring the bit on a plain `NSWindow`, this fails and the reclassifying
/// can go.
///
/// `#[ignore]`, and it has to be. `NSWindow` is main-thread-only and libtest
/// runs every test on a thread it spawned, so `MainThreadMarker::new()`
/// returns `None` here however the run is configured — `--test-threads=1`
/// included, which serialises the spawned threads rather than using the
/// process's own. Written as an ordinary test it took the early return on
/// every run and reported `ok`, which is the shape this file's neighbour
/// warns about: a test that quietly passes for want of a platform is worse
/// than one that is absent. Ignored, the run says `1 ignored` and the claim
/// is visibly unchecked rather than invisibly unchecked.
///
/// Run it deliberately, on the main thread, with:
///
/// ```text
/// cargo test -p srava-surface --test surfaces -- --ignored --test-threads=1
/// ```
#[test]
#[ignore = "NSWindow is main-thread-only and libtest has no main thread to offer"]
fn the_nonactivating_bit_is_refused_by_a_plain_window() {
    use objc2::{MainThreadMarker, MainThreadOnly as _};
    use objc2_app_kit::{NSBackingStoreType, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    if !has_window_server() {
        println!("skipped: no window server in this session");
        return;
    }
    // Not a skip any more: reaching here without a main thread means the
    // invocation above was not used, and saying `ok` would be the silence
    // this test was rewritten to stop telling.
    let mtm = MainThreadMarker::new()
        .expect("run with --ignored --test-threads=1; AppKit admits no other thread");

    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
    // SAFETY: a borderless off-screen window, built and dropped on the main
    // thread. It is never ordered in.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };

    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);

    assert!(
        !window
            .styleMask()
            .contains(NSWindowStyleMask::NonactivatingPanel),
        "a plain NSWindow now keeps .nonactivatingPanel; the reclassification \
         in appkit::reclassify may no longer be needed"
    );
}
