//! The helper's own wire, checked against the helper this build compiled.
//!
//! These are the seams a unit test cannot reach: what the Swift side actually
//! prints, and whether this side reads it. The conversion itself is tested in
//! `model` with no process involved, so what is left here is agreement
//! between two programs — the failure a shared repository invites and a
//! single-language test suite never sees.
//!
//! They need a real macOS and a real Screen Recording grant, so they are
//! skipped rather than failed anywhere else. A skipped test says so on
//! stdout; a test that quietly passes for want of a platform is worse than
//! one that is absent.

#![cfg(target_os = "macos")]

use std::process::{Command, Stdio};

use srava_macos::model::Geometry;

/// Where `build.rs` put the helper — the same one the adapter runs.
const HELPER: &str = env!("SRAVA_HELPER");

/// Runs the helper and waits for it — for a bounded time. An unbounded wait
/// on a helper that wedged is how a CI job once ran for 112 minutes.
fn helper(args: &[&str]) -> std::process::Output {
    let child = Command::new(HELPER)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the helper this build compiled");
    let pid = child.id();
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(child.wait_with_output());
    });
    let Ok(output) = finished.recv_timeout(std::time::Duration::from_secs(30)) else {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        panic!("the helper did not exit within 30 s: {args:?}");
    };
    output.expect("the helper's output")
}

/// The parser and the printer are the same version by construction — the
/// helper is compiled from this crate — but only if the field names agree.
/// A rename on one side and not the other compiles cleanly and fails here.
#[test]
fn the_helpers_geometry_parses_into_the_type_that_reads_it() {
    let output = helper(&["geometry"]);
    assert!(
        output.status.success(),
        "geometry failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let geometry: Geometry =
        serde_json::from_slice(&output.stdout).expect("the helper's own shape");

    assert!(
        !geometry.displays.is_empty(),
        "a running machine has at least one display"
    );

    // The pointer arrives fractional. This is the value flooring exists for,
    // and observing it here is what keeps that reasoning honest rather than
    // remembered — `994.32421875` was seen on the machine this was written on.
    let pointer = geometry.pointer;
    assert!(
        pointer.x.is_finite() && pointer.y.is_finite(),
        "the pointer must be a real position"
    );
}

/// The whole capture path, against a real display.
///
/// Skipped without the grant rather than failed: a machine that has not been
/// granted Screen Recording is a normal machine, and this is the by-hand list
/// made runnable rather than a gate every contributor must satisfy.
#[test]
fn in_capture_a_real_capture_is_a_png_of_the_size_it_reports() {
    let output = helper(&["geometry"]);
    assert!(output.status.success(), "geometry failed");
    let geometry: Geometry = serde_json::from_slice(&output.stdout).expect("the helper's shape");

    if !geometry.screen_recording {
        println!("skipped: Screen Recording is not granted to the process running this test");
        return;
    }

    let display = geometry.displays.first().expect("one display");
    let captured = helper(&["capture", &display.id.to_string(), "1280"]);
    if captured.status.code() == Some(2) {
        println!("skipped: ScreenCaptureKit declined the grant the preflight reported");
        return;
    }
    assert!(
        captured.status.success(),
        "capture failed: {}",
        String::from_utf8_lossy(&captured.stderr)
    );

    // The defect this design exists to avoid: `screencapture` reports exit 0
    // while writing nothing, so a clean exit is never enough on its own.
    assert!(
        !captured.stdout.is_empty(),
        "the helper exited cleanly and wrote nothing"
    );

    // The size that resulted, not the size that was asked for. Downscaling
    // preserves the aspect ratio, so only the longest side is pinned.
    let size = png_size(&captured.stdout).expect("a PNG with a readable header");
    assert!(
        size.0 <= 1280 && size.1 <= 1280,
        "the capture was not downscaled: {size:?}"
    );
    assert!(size.0 > 0 && size.1 > 0, "a capture of nothing: {size:?}");
}

/// An unknown subcommand is a usage error, not a silent success — the same
/// property the exit codes rest on everywhere else.
#[test]
fn an_unknown_subcommand_fails_rather_than_exiting_cleanly() {
    let output = helper(&["something_the_helper_has_never_heard_of"]);
    assert!(!output.status.success());
    assert_eq!(output.status.code(), Some(1), "unavailable, not refused");
}

/// A capture of a display that does not exist is unavailable — code 1 —
/// rather than refused. Code 2 means a grant to go and give, and telling a
/// person to grant something they already have is the failure this separates.
#[test]
fn sealed_a_missing_display_is_unavailable_rather_than_refused() {
    let output = helper(&["capture", "4294967295", "1280"]);
    assert!(!output.status.success());
    if output.status.code() == Some(2) {
        println!("skipped: Screen Recording is not granted, so the preflight refuses first");
        return;
    }
    assert_eq!(output.status.code(), Some(1));
}

/// Width and height from a PNG's IHDR chunk.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    Some((
        u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
        u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
    ))
}
