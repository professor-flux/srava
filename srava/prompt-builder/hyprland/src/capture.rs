//! One `hyprctl`+`grim` call for geometry and pixels, mirroring
//! `srava-macos::capture`'s shape: `at` stamped first, every display taken
//! with the pointer's first, `Unavailable` reported exactly once. Unlike
//! macOS, there is no preflight permission check here — a missing or
//! failing `grim` is `Unavailable`, never `Refused`; Linux has no
//! `Refused` (`prompt-builder/docs/design.md` §2, Hyprland).

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use srava_process::{TIMEOUT, wait_bounded};
use srava_prompt_builder::{Capture, Emit, Image, Instant, MediaType, Region, Taken};
use tracing::warn;

use crate::ipc;
use crate::model;

/// When set, srava's own windows are hidden (opacity 0) for the duration of
/// a capture and restored after. Off by default: srava's windows stay
/// visible in a capture, kept for debugging until this is trusted
/// (`prompt-builder/docs/design.md` §4). srava's own windows are
/// identified by `srava_window_class`.
pub const EXCLUDE_SELF_ENV: &str = "SRAVA_EXCLUDE_SELF";

/// Whether `class` is the window class this capture was given for srava's
/// own windows.
fn is_srava_window(class: &str, srava_class: &str) -> bool {
    class == srava_class
}

/// The addresses of srava's own mapped windows, from a raw `clients()`
/// listing.
fn srava_addresses(clients: &[serde_json::Value], srava_class: &str) -> Vec<String> {
    clients
        .iter()
        .filter(|c| {
            c.get("class")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|class| is_srava_window(class, srava_class))
        })
        .filter_map(|c| {
            c.get("address")
                .and_then(serde_json::Value::as_str)
                .map(String::from)
        })
        .collect()
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

#[derive(Debug, Default, Clone)]
pub struct HyprlandCapture {
    /// The window class that identifies srava's own windows, for
    /// self-exclusion. Set once at construction from configuration, never
    /// guessed here.
    srava_class: String,
}

impl HyprlandCapture {
    pub fn new(srava_class: impl Into<String>) -> Self {
        Self {
            srava_class: srava_class.into(),
        }
    }
}

/// Whether `EXCLUDE_SELF_ENV` is set. A free function, not a method: nothing
/// here reads from `self` — the env var is process-wide, not per-instance.
fn exclude_self() -> bool {
    std::env::var_os(EXCLUDE_SELF_ENV).is_some()
}

impl Capture for HyprlandCapture {
    fn take(&self, emit: Emit<Taken>) {
        // Stamped before anything else (prompt-builder/docs/design.md §2, Hyprland).
        let at = Instant::from_millis(now_ms());
        let srava_class = self.srava_class.clone();
        let exclude = exclude_self();
        let fallback = Arc::clone(&emit);
        let spawned = std::thread::Builder::new()
            .name("srava-hyprland-capture".into())
            .spawn(move || {
                let taken = take_now(at, &srava_class, exclude);
                emit(taken);
            });
        if let Err(e) = spawned {
            warn!(error = %e, "could not start the capture thread");
            fallback(Taken::Unavailable);
        }
    }

    fn crop(&self, image: Arc<Image>, region: Region, emit: Emit<Option<Image>>) {
        let fallback = Arc::clone(&emit);
        let spawned = std::thread::Builder::new()
            .name("srava-hyprland-crop".into())
            .spawn(move || {
                emit(crop_now(&image.bytes, region));
            });
        if let Err(e) = spawned {
            warn!(error = %e, "could not start the crop thread");
            fallback(None);
        }
    }
}

fn take_now(at: Instant, srava_class: &str, exclude_self: bool) -> Taken {
    let monitors = match ipc::monitors() {
        Ok(m) if !m.is_empty() => m,
        _ => {
            warn!("hyprctl reported no monitors");
            return Taken::Unavailable;
        }
    };
    let Ok(cursor) = ipc::cursorpos() else {
        warn!("could not read the pointer position");
        return Taken::Unavailable;
    };
    let Some(ordered) = model::ordered_by_pointer(&monitors, cursor) else {
        warn!("the pointer is on no monitor");
        return Taken::Unavailable;
    };
    let active = ipc::activewindow().ok().flatten();

    let hidden = if exclude_self {
        hide_srava_windows(srava_class)
    } else {
        Vec::new()
    };

    let images: Result<Vec<Image>, ()> = ordered.iter().map(|m| capture_output(&m.name)).collect();

    for address in &hidden {
        let _ = ipc::dispatch(&format!("setprop address:{address} opacity 1.0"));
    }

    let Ok(images) = images else {
        return Taken::Unavailable;
    };

    let Some(snapshot) = model::to_snapshot(&ordered, cursor, active.as_ref(), images, at) else {
        warn!("could not build a snapshot from this host's monitors");
        return Taken::Unavailable;
    };
    Taken::Ready(Box::new(snapshot))
}

/// Sets every srava window's opacity to 0, returning the addresses changed
/// so they can be restored. Best-effort: a `setprop` that fails leaves that
/// one window visible rather than aborting the capture. There is no
/// standalone `hyprctl setprop` request on this Hyprland version — a window
/// property is set through the `setprop` dispatcher, via `ipc::dispatch`,
/// and the property is named `opacity`, not `alpha`.
fn hide_srava_windows(srava_class: &str) -> Vec<String> {
    let Ok(clients) = ipc::clients() else {
        return Vec::new();
    };
    let addrs = srava_addresses(&clients, srava_class);
    for address in &addrs {
        let _ = ipc::dispatch(&format!("setprop address:{address} opacity 0.0"));
    }
    addrs
}

/// One output as a downscaled PNG, via `grim`. Mirrors `srava-macos`'s
/// `MAX_DIMENSION` ceiling.
const MAX_DIMENSION: u32 = 4096;

fn capture_output(name: &str) -> Result<Image, ()> {
    let child = Command::new("grim")
        .args(["-o", name, "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            warn!(error = %e, "grim could not be run");
        })?;
    let output = wait_bounded(child, TIMEOUT).map_err(|e| {
        warn!(monitor = name, reason = %e, "grim did not answer in time");
    })?;
    if !output.status.success() || output.stdout.is_empty() {
        warn!(output = %String::from_utf8_lossy(&output.stderr), "grim failed");
        return Err(());
    }
    let downscaled = downscale_if_needed(&output.stdout, MAX_DIMENSION)?;
    let size = image::load_from_memory(&downscaled)
        .map(|img| (img.width(), img.height()))
        .map_err(|_| ())?;
    Ok(Image {
        bytes: downscaled,
        mime: MediaType::new("image/png"),
        size: srava_prompt_builder::Size::new(size.0, size.1),
    })
}

fn downscale_if_needed(png: &[u8], max_dimension: u32) -> Result<Vec<u8>, ()> {
    let img = image::load_from_memory(png).map_err(|_| ())?;
    if img.width() <= max_dimension && img.height() <= max_dimension {
        return Ok(png.to_vec());
    }
    let resized = img.resize(
        max_dimension,
        max_dimension,
        image::imageops::FilterType::Lanczos3,
    );
    let mut out = Vec::new();
    resized
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|_| ())?;
    Ok(out)
}

fn crop_now(png: &[u8], region: Region) -> Option<Image> {
    let img = image::load_from_memory(png).ok()?;
    let cropped = img.crop_imm(
        region.origin().x().max(0).cast_unsigned(),
        region.origin().y().max(0).cast_unsigned(),
        region.size().width(),
        region.size().height(),
    );
    let mut out = Vec::new();
    cropped
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(Image {
        bytes: out,
        mime: MediaType::new("image/png"),
        size: srava_prompt_builder::Size::new(cropped.width(), cropped.height()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn srava_windows_are_matched_by_class_alone() {
        let clients = vec![
            json!({"class": "srava", "address": "0x1"}),
            json!({"class": "Alacritty", "address": "0x2"}),
            json!({"class": "srava", "address": "0x3"}),
        ];
        let addrs = srava_addresses(&clients, "srava");
        assert_eq!(addrs, vec!["0x1".to_string(), "0x3".to_string()]);
    }

    #[test]
    fn no_srava_windows_is_an_empty_list_not_an_error() {
        let clients = vec![json!({"class": "Alacritty", "address": "0x2"})];
        assert!(srava_addresses(&clients, "srava").is_empty());
    }

    #[test]
    #[ignore = "needs a live Hyprland with grim installed"]
    fn a_real_capture_on_this_host_returns_ready() {
        let capture = HyprlandCapture::new("srava-would-never-match-this");
        let (tx, rx) = std::sync::mpsc::channel();
        capture.take(Arc::new(move |t| {
            let _ = tx.send(t);
        }));
        let taken = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("a report");
        assert!(matches!(taken, Taken::Ready(_)), "{taken:?}");
    }
}
