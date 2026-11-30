//! Capture the moment: one helper call for geometry, one per display for
//! pixels.
//!
//! The obligations here are the platform's half of the invariants, and none
//! of them can be enforced from above:
//!
//! - `at` is stamped when the capture **begins**, never when it returns
//!   (`prompt-builder/docs/design.md` §2, One moment).
//! - srava's own windows are excluded per window, by `ScreenCaptureKit`'s own
//!   filter, rather than by filtering composited pixels. That happens in the
//!   helper, which is the only place that can do it.
//! - The pointer's screen is first.
//! - The platform's convention is converted exactly once, in `model`.
//! - The pointer is floored and placed inside the capture (§2, Inside the
//!   capture).
//! - Downscaling happens before encoding, and the size that resulted is read
//!   back from the PNG rather than assumed.
//! - `take` and `crop` each report exactly once, even when no thread can be
//!   started for them (`prompt-builder/docs/design.md` §1).

use std::io;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use srava_prompt_builder::{
    Capture, CapturePixels, Emit, Image, Instant, MediaType, NonEmpty, Point, Referent, Region,
    Size, Snapshot, Taken,
};
use tracing::{debug, warn};

use crate::model::{self, Geometry, LayoutError};
use crate::png;
use srava_process::{TIMEOUT, wait_bounded};

/// Where `build.rs` put the helper.
const HELPER: &str = env!("SRAVA_HELPER");

/// The longest side a capture is downscaled to.
///
/// A ceiling for displays larger than any srava is run on rather than a size
/// anything is reduced to today: the capture serves two readers, and the
/// harder to satisfy is the overlay, which draws it back over the screen it
/// came from at full size. An upscale a model would not notice is plainly
/// blurred to the person marking on it, so the capture is the backing store
/// and the display decides the size.
///
/// Measured on a 2940×1912 Retina display: 1280 gave 1280×832 at 620 KB and
/// visibly soft, the backing store gives 2940×1912 at 1.3 MB — four times
/// the pixels for twice the bytes, because `ScreenCaptureKit` renders the
/// composite at the size it is asked for instead of enlarging a smaller one.
const MAX_DIMENSION: u32 = 4096;

/// How far around the pointer counts as "this", in capture pixels, when
/// nothing named what was there.
const REFERENT_RADIUS: i32 = 96;

/// The helper's exit code for a refused capture, as opposed to a failed one.
///
/// Narrower than it looks: the helper exits 2 only from the screen-recording
/// preflight or the event tap's grant check. Every other non-zero exit —
/// including a capture that fails *after* the preflight said yes — is 1. So a
/// 2 reaching here always means a grant a person must go and give.
const REFUSED: i32 = 2;

/// Captures every display, the pointer's first.
#[derive(Debug, Clone, Copy)]
pub struct MacosCapture {
    max_dimension: u32,
    radius: i32,
}

impl Default for MacosCapture {
    fn default() -> Self {
        Self::new()
    }
}

impl MacosCapture {
    pub const fn new() -> Self {
        Self {
            max_dimension: MAX_DIMENSION,
            radius: REFERENT_RADIUS,
        }
    }
}

/// The longest edge a cropped region is sent at.
///
/// Large enough that small text inside it is legible, and never an
/// enlargement: a region already wider than this is only reduced, and one
/// smaller is sent at the size it was cut out. Reading is the whole purpose,
/// and interpolated pixels carry no more of it than the original had.
const CROP_BOUND: u32 = 1024;

impl Capture for MacosCapture {
    fn take(&self, emit: Emit<Taken>) {
        // A capture takes ~100 ms, which is 100 ms whatever asked would
        // otherwise be standing still.
        let this = *self;
        off_thread(
            named("srava-capture"),
            emit,
            Taken::Unavailable,
            move || this.snapshot(),
        );
    }

    /// The region, cut out of the capture on its own for reading.
    ///
    /// Done by the helper, which already holds the only image codec in this
    /// process: the crate that captures the screen is the one that can cut a
    /// piece out of what it captured, and adding a decoder to Rust for it
    /// would be a second one.
    ///
    /// On a thread of its own, as `take` is: a helper process and a decode
    /// of a whole screen, where every chord edge waits, would be a press
    /// that went unheard for as long as they took.
    fn crop(&self, image: Arc<Image>, region: Region, emit: Emit<Option<Image>>) {
        off_thread(named("srava-crop"), emit, None, move || {
            crop(&image, region)
        });
    }
}

/// Starts a thread with this name.
fn named(name: &'static str) -> impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()> {
    move |work| {
        std::thread::Builder::new()
            .name(name.into())
            .spawn(work)
            .map(drop)
    }
}

/// Runs `work` on a thread `spawn` starts, and reports what it returns.
///
/// When no thread can be started, reports `failed` at once instead: a port
/// that never answered would hold everything waiting on it — a prompt
/// waiting on its crop holds every later prompt behind it.
fn off_thread<T: Send + 'static>(
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
    emit: Emit<T>,
    failed: T,
    work: impl FnOnce() -> T + Send + 'static,
) {
    let fallback = Arc::clone(&emit);
    if let Err(e) = spawn(Box::new(move || emit(work()))) {
        tracing::error!(error = %e, "a thread could not be started");
        fallback(failed);
    }
}

/// The region, cut out of `image` by the helper.
fn crop(image: &Image, region: Region) -> Option<Image> {
    if image.bytes.is_empty() || region.size().is_empty() {
        return None;
    }
    let args = [
        "thumbnail".to_owned(),
        CROP_BOUND.to_string(),
        region.origin().x().to_string(),
        region.origin().y().to_string(),
        region.size().width().to_string(),
        region.size().height().to_string(),
    ];
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    cropped(helper_bytes_with(&borrowed, &image.bytes).ok()?)
}

/// What the helper wrote for a crop, as a picture: a PNG, at the size its
/// own header gives. `None` for anything that is not one.
fn cropped(bytes: Vec<u8>) -> Option<Image> {
    let size = png::dimensions(&bytes)?;
    Some(Image {
        mime: MediaType::new("image/png"),
        size,
        bytes,
    })
}

impl MacosCapture {
    /// One capture, start to finish. Separated from `take` so that the
    /// thread is the only thing `take` adds.
    fn snapshot(self) -> Taken {
        // The instant the capture *began*. Everything below takes tens of
        // milliseconds, and the point of the gesture is the screen a person
        // was looking at when they pressed — not when the bytes arrived.
        let at = now();

        let geometry: Geometry = match helper_json(&["geometry"]) {
            Ok(geometry) => geometry,
            Err(refused) => return refused,
        };

        // Asked, not inferred, and asked before anything is captured.
        if !geometry.screen_recording {
            warn!("Screen Recording is not granted; nothing was captured");
            return Taken::Refused;
        }

        let layout = match model::layout(geometry.pointer, &geometry.displays) {
            Ok(layout) => layout,
            Err(LayoutError::NoDisplays) => {
                warn!("the helper reported no displays");
                return Taken::Unavailable;
            }
            Err(LayoutError::PointerOnNoDisplay) => {
                // Briefly true while displays are being reconfigured.
                warn!("the pointer is on no display");
                return Taken::Unavailable;
            }
        };

        debug!(
            displays = geometry.displays.len(),
            screen = layout.pointer_screen.as_str(),
            "geometry read"
        );

        // Every display, ordered pointer-first, because a consumer wanting
        // another screen must not have to ask for a second snapshot — a
        // second snapshot is a different instant (prompt-builder/docs/design.md
        // §2, One moment).
        let mut screens = Vec::with_capacity(layout.outputs.len());
        for (index, output) in layout.outputs.iter().enumerate() {
            let image = match helper_bytes(&[
                "capture",
                &output.display_id.to_string(),
                &self.max_dimension.to_string(),
            ]) {
                Ok(image) => image,
                Err(refused) => return refused,
            };

            let Some(size) = png::dimensions(&image) else {
                warn!(
                    display = output.display_id,
                    bytes = image.len(),
                    "the helper produced something that is not a PNG"
                );
                return Taken::Unavailable;
            };

            debug!(
                display = output.display_id,
                bytes = image.len(),
                width = size.width(),
                height = size.height(),
                "display captured"
            );

            let Some(screen) = layout.screen(index, model::image(image, size)) else {
                return Taken::Unavailable;
            };
            screens.push(screen);
        }

        let Some(screens) = NonEmpty::from_vec(screens) else {
            return Taken::Unavailable;
        };

        // The pointer becomes capture pixels only here, against its own
        // screen's mapping — the conversion `Mapping` owns, which this
        // adapter does not duplicate.
        let first = screens.first();
        let Some(mapping) = first.mapping() else {
            warn!("the pointer's screen has a degenerate extent");
            return Taken::Unavailable;
        };
        let pointer = mapping.to_capture(layout.pointer);
        let pointer = place_inside(pointer, first.image.size);

        // Nothing names what is under the pointer here, so the region around
        // it is what was under it.
        let under = Referent::Region(model::region_around(
            pointer,
            first.image.bounds(),
            self.radius,
        ));
        let window = geometry.active.as_ref().map(|w| layout.window(w));

        // `Snapshot::new` refuses a pointer outside the first picture.
        // Reaching that would mean the flooring or the mapping above is
        // wrong, so it is reported as this adapter's failure rather than
        // passed on.
        if let Some(snapshot) = Snapshot::new(at, screens, pointer, window, Some(under)) {
            Taken::Ready(Box::new(snapshot))
        } else {
            warn!("this adapter built a snapshot Prompt Builder refuses");
            Taken::Unavailable
        }
    }
}

/// Places a converted pointer inside the capture
/// (`prompt-builder/docs/design.md` §2, Inside the capture).
///
/// `Mapping` floors, which is right, but a pointer exactly on a screen's far
/// edge floors to the capture's width — one past the last pixel, because a
/// rectangle is half-open. That is the intermittent, position-dependent
/// failure the guarantee exists to stop, so it is clamped here rather than
/// left to fail later.
fn place_inside(pointer: Point<CapturePixels>, size: Size<CapturePixels>) -> Point<CapturePixels> {
    let last_x = i32::try_from(size.width().saturating_sub(1)).unwrap_or(i32::MAX);
    let last_y = i32::try_from(size.height().saturating_sub(1)).unwrap_or(i32::MAX);
    Point::new(pointer.x().clamp(0, last_x), pointer.y().clamp(0, last_y))
}

/// Milliseconds since the epoch, stamped by this adapter because Prompt
/// Builder reads no clock.
fn now() -> Instant {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Instant::from_millis(millis)
}

/// A helper run as it is logged: its subcommand alone, since the
/// arguments after it can be where a person drew (`thumbnail`).
fn subcommand<'a>(args: &[&'a str]) -> &'a str {
    args.first().copied().unwrap_or("")
}

/// The status and stdout `helper_bytes` sees, mapped onto the two outcomes
/// `Taken` distinguishes.
///
/// Pure: the same `Output` always maps the same way, and nothing here logs —
/// `helper_bytes` logs by the helper's subcommand alone
/// (`prompt-builder/docs/conventions.md`, Writing), which this has no
/// business knowing.
fn outcome(output: Output) -> Result<Vec<u8>, Taken> {
    if !output.status.success() {
        return Err(match output.status.code() {
            Some(REFUSED) => Taken::Refused,
            _ => Taken::Unavailable,
        });
    }

    // The exact `screencapture` defect this design exists to avoid: exit 0
    // while writing nothing. Empty stdout on a success exit is an error, never
    // an empty capture.
    if output.stdout.is_empty() {
        return Err(Taken::Unavailable);
    }

    Ok(output.stdout)
}

/// Runs the helper and returns its stdout, mapping its exit code onto the two
/// outcomes `Taken` distinguishes.
fn helper_bytes(args: &[&str]) -> Result<Vec<u8>, Taken> {
    let child = Command::new(HELPER)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            warn!(helper = subcommand(args), error = %e, "could not run the helper");
            Taken::Unavailable
        })?;

    let output = wait_bounded(child, TIMEOUT).map_err(|e| {
        warn!(helper = subcommand(args), reason = %e, "the helper was killed");
        Taken::Unavailable
    })?;

    let success = output.status.success();
    let code = output.status.code();
    let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();

    outcome(output).inspect_err(|_| {
        if success {
            warn!(
                helper = subcommand(args),
                "the helper exited cleanly and wrote nothing"
            );
        } else {
            warn!(helper = subcommand(args), ?code, %reason, "the helper failed");
        }
    })
}

/// The same, with bytes written to the helper's stdin.
///
/// Separate because the write has to happen while the child is running: a
/// helper that reads all of stdin before writing, and a parent that writes
/// all of stdin before reading, deadlock once the image outgrows a pipe
/// buffer. The write is given its own thread for that reason.
fn helper_bytes_with(args: &[&str], stdin: &[u8]) -> Result<Vec<u8>, Taken> {
    let mut child = Command::new(HELPER)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            warn!(helper = subcommand(args), error = %e, "could not run the helper");
            Taken::Unavailable
        })?;

    if let Some(mut pipe) = child.stdin.take() {
        let bytes = stdin.to_vec();
        // Detached: if the helper exits early the write fails, and that is
        // reported by the exit code rather than by a broken pipe here.
        let spawn = std::thread::Builder::new()
            .name("srava-crop-in".into())
            .spawn(move || {
                use std::io::Write as _;
                let _ = pipe.write_all(&bytes);
            });
        if let Err(e) = spawn {
            warn!(error = %e, "could not write to the helper");
            let _ = child.kill();
            let _ = child.wait();
            return Err(Taken::Unavailable);
        }
    }

    let output = wait_bounded(child, TIMEOUT).map_err(|e| {
        warn!(helper = subcommand(args), reason = %e, "the helper was killed");
        Taken::Unavailable
    })?;

    if !output.status.success() || output.stdout.is_empty() {
        warn!(
            helper = subcommand(args),
            code = ?output.status.code(),
            "the helper produced no crop"
        );
        return Err(Taken::Unavailable);
    }
    Ok(output.stdout)
}

fn helper_json<T: serde::de::DeserializeOwned>(args: &[&str]) -> Result<T, Taken> {
    let bytes = helper_bytes(args)?;
    serde_json::from_slice(&bytes).map_err(|e| {
        warn!(helper = subcommand(args), error = %e, "could not read the helper's reply");
        Taken::Unavailable
    })
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::process::Child;

    use super::*;

    #[cfg(unix)]
    fn sh(script: &str) -> Child {
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("a shell")
    }

    /// 2 alone is a grant a person must give; every other failure, including a
    /// clean exit with nothing written, is unavailable rather than refused —
    /// telling a person to grant what they already have is the failure this
    /// separates. Unix only: it needs `/bin/sh`.
    #[cfg(unix)]
    #[test]
    fn sealed_exit_two_is_refused_and_any_other_failure_unavailable() {
        assert_eq!(
            outcome(wait_bounded(sh("exit 2"), TIMEOUT).expect("it exited")),
            Err(Taken::Refused)
        );
        assert_eq!(
            outcome(wait_bounded(sh("exit 1"), TIMEOUT).expect("it exited")),
            Err(Taken::Unavailable)
        );
        assert_eq!(
            outcome(wait_bounded(sh("true"), TIMEOUT).expect("it exited")),
            Err(Taken::Unavailable),
            "a clean exit with nothing written is unavailable, not a capture"
        );
        assert_eq!(
            outcome(wait_bounded(sh("printf x"), TIMEOUT).expect("it exited")),
            Ok(b"x".to_vec())
        );
    }

    /// The start of a PNG, as far as its header: all `cropped` reads.
    fn a_png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes
    }

    /// A port reports exactly once: when no thread can be started for a
    /// crop, it answers at once with none, rather than never — a prompt
    /// waiting on its crop would hold every later prompt behind it.
    #[test]
    fn a_crop_whose_thread_cannot_start_still_answers() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit<Option<Image>> = Arc::new(move |c| {
            sink.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(c);
        });
        off_thread(
            |_| Err(io::Error::other("no threads left")),
            emit,
            None,
            || Some(model::image(vec![1], Size::new(1, 1))),
        );
        assert_eq!(
            *seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            vec![None]
        );
    }

    #[test]
    fn a_thread_that_starts_reports_what_its_work_returned() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let emit: Emit<u8> = Arc::new(move |n| {
            sink.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(n);
        });
        off_thread(
            |work| {
                work();
                Ok(())
            },
            emit,
            0,
            || 7,
        );
        assert_eq!(
            *seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            vec![7]
        );
    }

    /// The helper writes a crop as a PNG, and its size is what the header
    /// says, not what was asked for: a region wider than the bound comes
    /// back reduced.
    #[test]
    fn a_crop_is_the_png_the_helper_wrote() {
        let crop = cropped(a_png(1024, 512)).expect("a PNG is a crop");
        assert_eq!(crop.mime, MediaType::new("image/png"));
        assert_eq!(crop.size, Size::new(1024, 512));
    }

    /// Anything else is no crop. Labelled as some other kind of image and
    /// sent anyway, it would be bytes an agent was told were a picture.
    #[test]
    fn an_answer_that_is_not_a_png_is_no_crop() {
        assert!(cropped(b"not an image".to_vec()).is_none());
    }

    /// The exit code that means "a person must grant this" is written twice,
    /// once in each language, and the helper's source is what this reads.
    #[test]
    fn refused_is_the_code_the_helper_exits_with() {
        let helper = include_str!("../helper/main.swift");
        assert!(
            helper.contains(&format!("let REFUSED: Int32 = {REFUSED}")),
            "main.swift's REFUSED is not {REFUSED}"
        );
    }
    use Size;

    #[test]
    fn in_capture_a_pointer_on_the_far_edge_is_placed_on_the_last_pixel() {
        let size = Size::new(1280, 832);
        assert_eq!(
            place_inside(Point::new(1280, 832), size),
            Point::new(1279, 831)
        );
    }

    #[test]
    fn a_pointer_already_inside_is_left_alone() {
        let size = Size::new(1280, 832);
        assert_eq!(place_inside(Point::new(0, 0), size), Point::new(0, 0));
        assert_eq!(
            place_inside(Point::new(640, 400), size),
            Point::new(640, 400)
        );
    }

    #[test]
    fn a_negative_pointer_is_placed_at_the_origin() {
        let size = Size::new(1280, 832);
        assert_eq!(place_inside(Point::new(-5, -5), size), Point::new(0, 0));
    }

    #[test]
    fn the_stamped_instant_is_a_real_one() {
        // Sanity, not precision: a clock that returns 0 would make every
        // snapshot claim the epoch.
        assert!(now().as_millis() > 1_600_000_000_000);
    }

    /// A helper run is logged by its subcommand alone: `thumbnail`'s
    /// arguments are the region a person drew.
    #[test]
    fn a_helper_run_is_logged_by_its_subcommand_alone() {
        assert_eq!(
            subcommand(&["thumbnail", "1024", "12", "34", "56", "78"]),
            "thumbnail"
        );
        assert_eq!(subcommand(&[]), "");
    }
}
