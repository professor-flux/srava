//! Compiles the Swift helper into `OUT_DIR` and tells the crate where it is.
//!
//! Building it here rather than shipping a binary means the JSON the helper
//! prints and the parser that reads it are always the same version. There is
//! nothing to install alongside srava and nothing to keep in step by hand.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=helper");

    // Only macOS builds the helper. On any other host this crate still
    // compiles, so a workspace-wide `cargo check` is not broken by platform —
    // which matters because the core is developed and tested on Linux.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        println!("cargo:rustc-env=SRAVA_HELPER=/nonexistent/srava-helper");
        return;
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out =
        PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("srava-helper");

    let status = Command::new("swiftc")
        .args(["-O", "-target"])
        // ScreenCaptureKit's SCScreenshotManager needs 14.
        .arg(format!(
            "{}-apple-macosx14.0",
            std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "arm64".into())
        ))
        .arg("-o")
        .arg(&out)
        .arg(manifest.join("helper/main.swift"))
        .status();

    match status {
        Ok(status) if status.success() => {}
        Ok(status) => panic!(
            "swiftc failed with {status} while building the macOS helper.\n\
             The helper reaches the pointer, the displays, ScreenCaptureKit \
             and the event tap, none of which are reachable from Rust here."
        ),
        Err(error) => panic!(
            "could not run swiftc: {error}.\n\
             Install the Xcode command line tools: xcode-select --install"
        ),
    }

    println!("cargo:rustc-env=SRAVA_HELPER={}", out.display());
}
