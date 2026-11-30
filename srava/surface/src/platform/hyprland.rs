//! Hyprland's own window mechanics — placement, pinning, click-through,
//! focus — the sibling of `appkit.rs` for this platform (`docs/conventions.md`,
//! "Code for one platform is `cfg(target_os = …)`-gated"). srava's own
//! windows are Surface's, so their platform mechanics live here, not in
//! `srava-hyprland`, which this reaches only for `hyprctl` itself
//! (`srava_hyprland::ipc`).
//!
//! Unlike `appkit.rs`, there is no `Kind` here and no per-window native
//! handle: `AppKit` hands back a live `NSWindow` pointer to reclassify and
//! animate directly, but Hyprland is reached only as a subprocess
//! (`srava_hyprland::ipc`), and a specific window is named to it by its
//! Hyprland *address* — a string `hyprctl clients -j` reports, not
//! anything Tauri hands back. `address_of` is this file's answer to
//! `appkit::pointer`/`screen_under`: the lookup a caller does once to turn
//! a Tauri window into the handle every other function here takes.
//!
//! No drop, lift or resize-in-flight animation exists here, by design: a
//! card on Linux appears and disappears, it does not travel.

#![cfg(target_os = "linux")]

use srava_hyprland::ipc;

/// The one window rule every srava window needs, matched by class. Built
/// as a string here so it's a test on any host; only `apply` (below) runs
/// it through `hyprctl`.
///
/// `windowrulev2` is deprecated on this Hyprland version — it refuses with
/// `"windowrulev2 is deprecated. Correct syntax can be found on the wiki."`
/// and applies nothing. The replacement syntax is `windowrule = match:PROP
/// VALUE, effect1 value1, effect2 value2`, with explicit `true`/`false` for
/// bool effects (a bare `float` alone fails
/// with `"invalid field float: missing a value"`). Effect names confirmed
/// against Hyprland's own dynamic-effects table: `no_anim`, `no_blur`,
/// `no_shadow`; there is no `no_border` for a window rule (`decorate false`
/// is the equivalent — it also turns off any titlebar). `no_initial_focus`
/// because Hyprland focuses a window as it maps, and `Surface::show` never
/// takes the keyboard: a card that must hold it asks for it
/// (`give_keyboard`), and the listening panel must never take it from what
/// a person is pointing at. `move` opens every window at [`PARKED`], so a
/// window is never seen where Hyprland first puts it: it is mapped once,
/// out of sight, and only ever moved from there and back (`park`).
/// `move` is monitor-local, so [`PARKED`] lands off every monitor from any
/// of them.
pub(crate) fn window_rule_command(class: &str) -> String {
    let (x, y) = PARKED;
    format!(
        "match:class ^({class})$, float true, pin true, decorate false, \
         no_anim true, no_blur true, no_shadow true, no_initial_focus true, \
         move {x} {y}"
    )
}

/// Where a srava window waits while it is not on screen: far outside any
/// monitor, still mapped. Hiding a window instead unmaps it, and mapping it
/// again takes Hyprland up to a second — confirmed live: the listening
/// panel was seen at Hyprland's default place and size, then jumping, or
/// never placed at all.
pub(crate) const PARKED: (i32, i32) = (-20000, -20000);

/// The rule that keeps the window titled `title` from ever taking focus —
/// the Linux half of `appkit::Kind::ignores_mouse`: with focus following
/// the pointer, a surface a person points through would otherwise take the
/// keyboard from what they are pointing at. A dynamic effect, so it holds
/// for the window's whole life. A srava title holds no regex metacharacter
/// (`surface/src/surfaces/*/mod.rs`'s `Spec`s).
pub(crate) fn never_focus_command(title: &str) -> String {
    format!("match:title ^({title})$, no_focus true")
}

pub(crate) fn place_command(address: &str, x: i32, y: i32) -> String {
    format!("movewindowpixel exact {x} {y},address:{address}")
}

pub(crate) fn resize_command(address: &str, width: u32, height: u32) -> String {
    format!("resizewindowpixel exact {width} {height},address:{address}")
}

/// A frame, as Hyprland is asked for it: sized, then moved so its top-left
/// is the frame's — `resizewindowpixel` resizes about the centre, so the
/// move comes last (`cover_desktop`'s doc).
pub(crate) fn frame_commands(address: &str, frame: crate::window::place::Rect) -> [String; 2] {
    [
        resize_command(address, pixels(frame.width), pixels(frame.height)),
        place_command(address, coordinate(frame.x), coordinate(frame.y)),
    ]
}

pub(crate) fn focus_command(address: &str) -> String {
    format!("focuswindow address:{address}")
}

/// Applies srava's one window rule, matched by `class` — pin, float,
/// undecorated, no animation/blur/shadow from Hyprland's own compositor
/// effects (the surface draws its own).
///
/// Best-effort, like every fallible native call in `appkit.rs`: a rule that
/// fails to apply leaves a window Hyprland tiles like any other, worth a
/// warning and not worth refusing to show it.
pub(crate) fn apply(class: &str) {
    if let Err(e) = ipc::keyword("windowrule", &window_rule_command(class)) {
        tracing::warn!(error = %e, "could not apply srava's window rule");
    }
}

/// Applies [`never_focus_command`] for `title`. Best-effort, as `apply`.
pub(crate) fn never_focus(title: &str) {
    if let Err(e) = ipc::keyword("windowrule", &never_focus_command(title)) {
        tracing::warn!(error = %e, "could not keep a surface from taking focus");
    }
}

/// Moves the window at `address`, titled `title`, to [`PARKED`] — the
/// Linux meaning of hiding a surface. A parked window that held the
/// keyboard hands it back to the window focused before it: Hyprland moves
/// focus on unmapping, but not on a move.
pub(crate) fn park(address: &str, title: &str) {
    let (x, y) = PARKED;
    place(address, x, y);
    let focused = ipc::activewindow().ok().flatten();
    if focused.is_some_and(|window| window.title == title)
        && let Err(e) = ipc::dispatch("focuscurrentorlast")
    {
        tracing::warn!(error = %e, "a hidden surface could not hand the keyboard back");
    }
}

/// Moves the window at `address` so its top-left lands at `(x, y)`, in the
/// desktop's own pixel coordinates.
pub(crate) fn place(address: &str, x: i32, y: i32) {
    if let Err(e) = ipc::dispatch(&place_command(address, x, y)) {
        tracing::warn!(error = %e, "a surface could not be placed");
    }
}

/// Focuses the window at `address`, which on Hyprland raises it as part of
/// the same dispatch — there is no separate "bring forward without the
/// keyboard" call here the way `appkit::bring_forward` is a call of its
/// own; a card that asks for the keyboard is already brought to the front.
pub(crate) fn give_keyboard(address: &str) {
    if let Err(e) = ipc::dispatch(&focus_command(address)) {
        tracing::warn!(error = %e, "a surface could not be given the keyboard");
    }
}

/// Moves and sizes the window at `address` to cover `frame` exactly — the
/// capture's own output rect, in the desktop's top-left, pixel convention
/// (matching `srava_hyprland::model`'s own coordinates, no flip needed).
///
/// No animation-in-flight tracking the way `appkit::cover_desktop` needs
/// none either: the overlay is placed once per mark, not travelled to.
///
/// Covers `frame`, in the desktop's top-left convention (`set_frame`).
pub(crate) fn cover_desktop(address: &str, frame: (f64, f64, f64, f64)) {
    let (x, y, width, height) = frame;
    set_frame(
        address,
        crate::window::place::Rect::new(x, y, width, height),
    );
}

/// A desktop coordinate, in `hyprctl`'s own pixel grid. `as` truncates and
/// saturates rather than wrapping (defined behaviour since Rust 1.45): a
/// coordinate this far out of an `i32`'s range is already a caller bug this
/// cannot fix.
fn coordinate(value: f64) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "hyprctl's pixel grid is integral; truncation here is `as`'s documented, defined saturating behaviour"
    )]
    {
        value as i32
    }
}

/// A size, in `hyprctl`'s own pixel grid: never negative, truncated at this
/// one boundary rather than at every call site that needs a `u32` for
/// `frame_commands`.
pub(crate) fn pixels(value: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "hyprctl's pixel grid is integral; `.max(0.0)` already clamps out the one way this cast could lose a sign"
    )]
    {
        value.max(0.0) as u32
    }
}

/// The one native binding this platform needs: GTK3's own click-through,
/// confirmed against this workspace's exact `gtk`/`gdk` (`0.18.2`, `cargo
/// tree -p tauri -i gtk`) rather than docs.rs guesswork. Whether a real
/// click actually reaches whatever is behind the window once this runs is
/// unverified live: a check for a person's hands (`surface/docs/design.md`
/// §4).
///
/// Best-effort and a no-op before the window is GDK-realized, like every
/// fallible native call here — `click_through_once_realized` (below) is
/// what a caller actually wants, since this alone silently does nothing if
/// called too early.
pub(crate) fn click_through(window: &tauri::WebviewWindow<tauri::Wry>, pass_through: bool) {
    use gtk::prelude::WidgetExt;
    let Ok(gtk_window) = window.gtk_window() else {
        tracing::warn!("could not reach this window's GTK handle");
        return;
    };
    let Some(gdk_surface) = gtk_window.window() else {
        tracing::warn!("window not yet realized; cannot set click-through");
        return;
    };
    gdk_surface.set_pass_through(pass_through);
}

/// Makes `window` click-through the moment it actually has a GDK surface to
/// set the property on — not before, and not assumed to already be true by
/// the time this is called.
///
/// Confirmed live: a window fresh out of
/// `WebviewWindowBuilder::build()`, and even one right after an explicit,
/// synchronous `.show()` on the same thread, both have `gtk_window()?.window()
/// == None` — `.show()` only asks Tauri/tao to map the window; GTK does not
/// actually realize it (create its `GdkWindow`) until a later turn of its own
/// main loop. GTK's `realize` signal fires exactly at that turn, so this
/// connects to it instead of guessing at a delay. Once realized, the
/// property holds for the window's life, confirmed live across a hide/show
/// cycle, so this only ever needs to run once, safe to call at boot before
/// the window has ever been shown (`surface/src/lib.rs`'s `windows()`, the
/// one caller).
pub(crate) fn click_through_once_realized(
    window: &tauri::WebviewWindow<tauri::Wry>,
    pass_through: bool,
) {
    use gtk::prelude::WidgetExt;
    let Ok(gtk_window) = window.gtk_window() else {
        tracing::warn!("could not reach this window's GTK handle; not made click-through");
        return;
    };
    if gtk_window.window().is_some() {
        // Already realized — a later, defensive call; `windows()`'s own
        // call happens before any surface is ever shown, so this branch is
        // not expected to run there, only to be correct if it ever is.
        click_through(window, pass_through);
        return;
    }
    let window = window.clone();
    gtk_window.connect_realize(move |_| click_through(&window, pass_through));
}

/// Takes the pointer over `region` of `window` alone — in the window's own
/// top-left logical pixels (`place::input_region`) — and lets every click
/// elsewhere on it through to whatever is behind. The Linux half of
/// `appkit::take_pointer_within`: GTK3 has no per-event "ignore the mouse",
/// so the window is given an input region instead.
///
/// Set on the `GtkWindow` widget (`gtk_widget_input_shape_combine_region`),
/// not on its `GdkWindow` directly: GTK3 keeps a widget's region and
/// intersects it with its own client-side-decoration region each time the
/// window is allocated, and applies it on `realize` if the window has no
/// `GdkWindow` yet; a region set on the `GdkWindow` would be overwritten by
/// the next resize (`gtk/gtkwidget.c`, `gtk_widget_update_input_shape`).
/// Whatever is not taken takes no pointer — and so, under focus that
/// follows the pointer, no keyboard either.
///
/// On the main thread, where GTK must be reached; best-effort, as every
/// fallible native call here.
pub(crate) fn take_pointer_only(
    window: &tauri::WebviewWindow<tauri::Wry>,
    region: crate::window::place::Rect,
) {
    let handle = window.clone();
    let result = window.run_on_main_thread(move || {
        use gtk::prelude::WidgetExt;
        let Ok(gtk_window) = handle.gtk_window() else {
            tracing::warn!(
                "could not reach this window's GTK handle; its shadow takes the pointer"
            );
            return;
        };
        let rect = gtk::cairo::RectangleInt::new(
            coordinate(region.x),
            coordinate(region.y),
            coordinate(region.width.max(0.0)),
            coordinate(region.height.max(0.0)),
        );
        gtk_window.input_shape_combine_region(Some(&gtk::cairo::Region::create_rectangle(&rect)));
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "could not reach the main thread to shape a window's input");
    }
}

/// How long a queued job waits for the window it acts on to be mapped.
/// `Surface::show` only asks GTK to map a window; Hyprland lists it some
/// milliseconds later, once the main thread has run again.
const MAPPED_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// How often that wait asks Hyprland again.
const MAPPED_POLL: std::time::Duration = std::time::Duration::from_millis(15);

/// Runs `job` on srava's one Hyprland thread, after every job queued before
/// it — the sibling of `on_ns_window`'s main-thread queue, and ordered the
/// same way, so a drop, its resize and its keyboard land in the order they
/// were asked for.
///
/// Off the main thread because it must be: a window asked to show there is
/// mapped only once the main thread runs again, so a job that waited for
/// the mapping *on* the main thread would wait for itself — confirmed live:
/// a card's address lookup timed out every time and the card was left where
/// Hyprland first put it, in the middle of the screen.
pub(crate) fn later(job: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static QUEUE: std::sync::OnceLock<Option<std::sync::mpsc::Sender<Job>>> =
        std::sync::OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("srava-hyprland-windows".into())
            .spawn(move || {
                for job in receiver {
                    job();
                }
            });
        match spawned {
            Ok(_) => Some(sender),
            Err(e) => {
                tracing::warn!(error = %e, "no Hyprland window thread; srava's windows stay where they are");
                None
            }
        }
    });
    if let Some(queue) = queue
        && queue.send(Box::new(job)).is_err()
    {
        tracing::warn!("the Hyprland window thread has gone; a window was not moved");
    }
}

/// The address of the window titled `title`, waiting up to [`MAPPED_WAIT`]
/// for it to be mapped — a window's first appearance, the one time it maps
/// (`park`). Looked up every time rather than cached: a lookup costs one
/// `hyprctl` call, and a cache would outlive a window Hyprland renamed.
///
/// Only ever called from a [`later`] job; waiting on the main thread is the
/// mistake that function exists to prevent.
pub(crate) fn mapped_address(title: &str) -> Option<String> {
    let deadline = std::time::Instant::now() + MAPPED_WAIT;
    loop {
        if let Some(found) = address_of(title) {
            return Some(found);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(MAPPED_POLL);
    }
}

/// Where the pointer is, in the desktop's logical pixels.
pub(crate) fn pointer() -> Option<(f64, f64)> {
    let at = ipc::cursorpos()
        .inspect_err(|e| tracing::warn!(error = %e, "could not read the pointer"))
        .ok()?;
    Some((f64::from(at.x), f64::from(at.y)))
}

/// The usable part of the monitor under `pointer` — its logical frame less
/// what bars hold back — in the desktop's top-left convention, the one
/// `place::hud_top_left` and `place::card_top_left` take.
pub(crate) fn visible_under(pointer: (f64, f64)) -> Option<crate::window::place::Rect> {
    let monitors = ipc::monitors()
        .inspect_err(|e| tracing::warn!(error = %e, "could not read the monitors"))
        .ok()?;
    monitors
        .iter()
        .map(visible)
        .find(|(frame, _)| frame.contains(pointer))
        .map(|(_, usable)| usable)
}

/// A monitor's logical frame, and the part of it bars leave usable.
/// `hyprctl monitors` reports its size in physical pixels and its place
/// and reservations in logical ones.
fn visible(
    monitor: &srava_hyprland::model::Monitor,
) -> (crate::window::place::Rect, crate::window::place::Rect) {
    use crate::window::place::Rect;
    let (width, height) = monitor.logical_size();
    let frame = Rect::new(f64::from(monitor.x), f64::from(monitor.y), width, height);
    let [left, top, right, bottom] = monitor.reserved.map(f64::from);
    let usable = Rect::new(
        frame.x + left,
        frame.y + top,
        (frame.width - left - right).max(0.0),
        (frame.height - top - bottom).max(0.0),
    );
    (frame, usable)
}

/// Gives the window at `address` exactly `frame`, size and top-left, in one
/// batch (`frame_commands`). Hyprland sizes a srava window, never the
/// toolkit: GTK takes a size asked of a window only until Hyprland has
/// placed it, and ignores every one after — confirmed live, a card grew to
/// 460 in its page while its window stayed 120, cut off at the bottom.
pub(crate) fn set_frame(address: &str, frame: crate::window::place::Rect) {
    let [resize, place] = frame_commands(address, frame);
    if let Err(e) = ipc::dispatch_batch(&[&resize, &place]) {
        tracing::warn!(error = %e, "a surface could not be framed");
    }
}

/// Where the window at `address` has its top-left now, or `None` for one
/// Hyprland no longer lists.
pub(crate) fn top_left_of(address: &str) -> Option<(f64, f64)> {
    let clients = ipc::clients().ok()?;
    clients.into_iter().find_map(|client| {
        if client.get("address")?.as_str()? != address {
            return None;
        }
        let at = client.get("at")?.as_array()?;
        Some((at.first()?.as_f64()?, at.get(1)?.as_f64()?))
    })
}

/// Finds the Hyprland client whose title is exactly `title`, and returns
/// its address — the one thing every function above needs and Tauri has no
/// way to hand back directly.
///
/// Matched by title, not class: every srava window shares one class
/// (`apply`'s `class` argument, matched by the window rule), but each has
/// its own distinct title (`surface/src/surfaces/*/mod.rs`'s `Spec`s), so
/// title is what tells two srava windows apart in `hyprctl clients -j`'s
/// list. `None` when no client matches — a window not yet mapped (never
/// shown) has no Hyprland client at all.
pub(crate) fn address_of(title: &str) -> Option<String> {
    let clients = ipc::clients().ok()?;
    clients.into_iter().find_map(|client| {
        let object = client.as_object()?;
        if object.get("title")?.as_str()? == title {
            object.get("address")?.as_str().map(str::to_owned)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_rule_matches_only_sravas_class() {
        let cmd = window_rule_command("srava");
        assert!(cmd.contains("match:class ^(srava)$"));
        assert!(cmd.contains("float true"));
        assert!(cmd.contains("pin true"));
        assert!(
            cmd.contains("no_initial_focus true"),
            "showing never takes the keyboard"
        );
        assert!(
            cmd.contains("move -20000 -20000"),
            "a window first maps out of sight"
        );
    }

    #[test]
    fn never_focus_matches_only_its_own_title() {
        assert_eq!(
            never_focus_command("srava — mark"),
            "match:title ^(srava — mark)$, no_focus true"
        );
    }

    #[test]
    fn place_and_resize_name_the_exact_address_and_pixels() {
        assert_eq!(
            place_command("0xabc", 100, 200),
            "movewindowpixel exact 100 200,address:0xabc"
        );
        assert_eq!(
            resize_command("0xabc", 400, 300),
            "resizewindowpixel exact 400 300,address:0xabc"
        );
    }

    #[test]
    fn a_frame_is_sized_by_hyprland_then_moved_to_its_top_left() {
        let frame = crate::window::place::Rect::new(2720.0, 34.0, 320.0, 460.0);
        assert_eq!(
            frame_commands("0xabc", frame),
            [
                "resizewindowpixel exact 320 460,address:0xabc",
                "movewindowpixel exact 2720 34,address:0xabc",
            ]
        );
    }

    #[test]
    fn focus_names_the_exact_address() {
        assert_eq!(focus_command("0xabc"), "focuswindow address:0xabc");
    }

    fn monitor(scale: f64, reserved: [i32; 4]) -> srava_hyprland::model::Monitor {
        srava_hyprland::model::Monitor {
            name: "DP-3".into(),
            width: 2880,
            height: 1800,
            x: 1920,
            y: 0,
            scale,
            focused: true,
            reserved,
            transform: 0,
        }
    }

    #[test]
    fn a_monitors_frame_is_logical_and_its_bars_are_held_back() {
        let (frame, usable) = visible(&monitor(1.5, [0, 26, 0, 0]));
        assert_eq!(
            frame,
            crate::window::place::Rect::new(1920.0, 0.0, 1920.0, 1200.0)
        );
        assert_eq!(
            usable,
            crate::window::place::Rect::new(1920.0, 26.0, 1920.0, 1174.0)
        );
    }

    #[test]
    fn a_monitor_reporting_no_scale_is_read_at_one() {
        let (frame, _) = visible(&monitor(0.0, [0; 4]));
        assert_eq!(
            frame,
            crate::window::place::Rect::new(1920.0, 0.0, 2880.0, 1800.0)
        );
    }
}
