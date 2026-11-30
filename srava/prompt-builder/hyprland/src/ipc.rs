//! `hyprctl` as a subprocess: the same "a process, not bindings" pattern
//! `srava-macos` uses for its Swift helper, applied to a binary Hyprland
//! already ships. `srava_process::wait_bounded` gives every call the same
//! deadline discipline the helper calls get.

use std::process::{Command, Stdio};

use crate::model::{ActiveWindow, Bind, CursorPos, Monitor};
use srava_process::{TIMEOUT, wait_bounded};

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("not running under Hyprland")]
    NotHyprland,
    #[error("hyprctl could not be run: {0}")]
    Spawn(#[source] std::io::Error),
    #[error("hyprctl did not answer in time")]
    Wedged,
    #[error("hyprctl reported a failure: {0}")]
    Failed(String),
    #[error("hyprctl's answer could not be read: {0}")]
    Malformed(#[source] serde_json::Error),
}

/// Refuses to run `hyprctl` when `HYPRLAND_INSTANCE_SIGNATURE` (`signature`)
/// is unset: with no socket to reach, it would fail more slowly and say
/// less. Takes the value already read, so it is tested without changing
/// the environment, which is `unsafe` and this crate forbids.
fn require_hyprland(signature: Option<&std::ffi::OsStr>) -> Result<(), IpcError> {
    match signature {
        None => Err(IpcError::NotHyprland),
        Some(_) => Ok(()),
    }
}

fn run(args: &[&str]) -> Result<Vec<u8>, IpcError> {
    require_hyprland(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").as_deref())?;
    let child = Command::new("hyprctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(IpcError::Spawn)?;
    let output = wait_bounded(child, TIMEOUT).map_err(|_| IpcError::Wedged)?;
    if !output.status.success() {
        return Err(IpcError::Failed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(output.stdout)
}

fn run_json<T: serde::de::DeserializeOwned>(args: &[&str]) -> Result<T, IpcError> {
    let bytes = run(args)?;
    serde_json::from_slice(&bytes).map_err(IpcError::Malformed)
}

/// # Errors
///
/// [`IpcError::NotHyprland`] if `HYPRLAND_INSTANCE_SIGNATURE` is unset,
/// [`IpcError::Spawn`] if `hyprctl` could not be started,
/// [`IpcError::Wedged`] if it did not answer within [`TIMEOUT`],
/// [`IpcError::Failed`] if it exited with a failure, or
/// [`IpcError::Malformed`] if its answer was not the JSON expected.
pub fn monitors() -> Result<Vec<Monitor>, IpcError> {
    run_json(&["-j", "monitors"])
}

/// # Errors
///
/// See [`monitors`]'s `# Errors` — the same failure modes apply here.
pub fn cursorpos() -> Result<CursorPos, IpcError> {
    run_json(&["-j", "cursorpos"])
}

/// # Errors
///
/// See [`monitors`]'s `# Errors` — the same failure modes apply here.
pub fn binds() -> Result<Vec<Bind>, IpcError> {
    run_json(&["-j", "binds"])
}

/// # Errors
///
/// See [`monitors`]'s `# Errors` — the same failure modes apply here.
pub fn activewindow() -> Result<Option<ActiveWindow>, IpcError> {
    active_window(&run(&["-j", "activewindow"])?)
}

/// `hyprctl -j activewindow`'s answer: a bare `{}` when nothing is focused.
fn active_window(answer: &[u8]) -> Result<Option<ActiveWindow>, IpcError> {
    if answer.trim_ascii() == b"{}" {
        return Ok(None);
    }
    serde_json::from_slice(answer)
        .map(Some)
        .map_err(IpcError::Malformed)
}

/// # Errors
///
/// See [`monitors`]'s `# Errors` — the same failure modes apply here.
pub fn clients() -> Result<Vec<serde_json::Value>, IpcError> {
    run_json(&["-j", "clients"])
}

/// # Errors
///
/// See [`monitors`]'s `# Errors`; [`IpcError::Failed`] also when Hyprland
/// refuses the dispatch, never [`IpcError::Malformed`].
pub fn dispatch(args: &str) -> Result<(), IpcError> {
    answered_ok(&run(&dispatch_argv(args))?)
}

/// Whether a single request was done. `hyprctl` exits successfully when
/// Hyprland refuses one too (an unknown dispatcher, submap or option) and
/// answers with why instead of `ok`.
fn answered_ok(answer: &[u8]) -> Result<(), IpcError> {
    batch_failure(answer).map_or(Ok(()), |refused| Err(IpcError::Failed(refused)))
}

/// `hyprctl`'s argv for dispatching `args`. `--` ends `hyprctl`'s own
/// flags: without it a negative number is read as one, and `movewindowpixel
/// exact -20000 -20000,…` prints the usage and fails.
fn dispatch_argv(args: &str) -> Vec<&str> {
    ["dispatch", "--"]
        .into_iter()
        .chain(args.split_whitespace())
        .collect()
}

/// Dispatches every one of `dispatches`, in order, as one `hyprctl --batch`
/// request, so Hyprland applies them together: a window resized and then
/// moved is never drawn resized about its centre in between.
///
/// # Errors
///
/// See [`monitors`]'s `# Errors`; [`IpcError::Failed`] also when any one
/// dispatch is refused.
pub fn dispatch_batch(dispatches: &[&str]) -> Result<(), IpcError> {
    answered_ok(&run(&["--batch", &batch_request(dispatches)])?)
}

/// One batch request of `dispatches`. Taken whole, as one argv item, so no
/// negative coordinate inside it is read as a `hyprctl` flag.
fn batch_request(dispatches: &[&str]) -> String {
    dispatches
        .iter()
        .map(|dispatch| format!("dispatch {dispatch}"))
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// What a batch refused, or `None` when every dispatch answered `ok` —
/// `hyprctl --batch` prints one answer per request, blank lines between.
fn batch_failure(answer: &[u8]) -> Option<String> {
    let refused: Vec<&str> = std::str::from_utf8(answer)
        .unwrap_or("unreadable answer")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "ok")
        .collect();
    (!refused.is_empty()).then(|| refused.join("; "))
}

/// Sets Hyprland keyword `name` to `value`, taken whole as one argument
/// so no part of it is split or read as a flag.
///
/// Hyprland answers `ok` to a keyword it does not know, so only a refused
/// value is seen as a failure.
///
/// # Errors
///
/// See [`monitors`]'s `# Errors`; [`IpcError::Failed`] also when Hyprland
/// refuses the value, never [`IpcError::Malformed`].
pub fn keyword(name: &str, value: &str) -> Result<(), IpcError> {
    answered_ok(&run(&["keyword", name, value])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_negative_coordinate_is_never_read_as_a_flag() {
        assert_eq!(
            dispatch_argv("movewindowpixel exact -20000 -20000,address:0xabc"),
            [
                "dispatch",
                "--",
                "movewindowpixel",
                "exact",
                "-20000",
                "-20000,address:0xabc"
            ]
        );
    }

    #[test]
    fn a_batch_is_one_request_of_dispatches_in_order() {
        assert_eq!(
            batch_request(&[
                "resizewindowpixel exact 1 2,address:0xabc",
                "movewindowpixel exact -3 4,address:0xabc"
            ]),
            "dispatch resizewindowpixel exact 1 2,address:0xabc ; dispatch movewindowpixel exact -3 4,address:0xabc"
        );
    }

    #[test]
    fn a_batch_fails_when_any_dispatch_is_refused() {
        assert_eq!(batch_failure(b"ok\n\n\nok\n"), None);
        assert_eq!(
            batch_failure(b"ok\n\n\nInvalid dispatcher\n"),
            Some("Invalid dispatcher".to_owned())
        );
    }

    #[test]
    fn a_request_hyprland_refuses_is_a_failure_though_hyprctl_exits_ok() {
        assert!(answered_ok(b"ok\n").is_ok());
        assert!(matches!(
            answered_ok(b"Cannot set submap x, submap doesn't exist (wasn't registered!)\n"),
            Err(IpcError::Failed(_))
        ));
        assert!(matches!(
            answered_ok(b"config option <general:x> does not exist.\n"),
            Err(IpcError::Failed(_))
        ));
    }

    #[test]
    fn without_hyprland_signature_every_call_fails_closed_not_by_hanging() {
        assert!(matches!(require_hyprland(None), Err(IpcError::NotHyprland)));
        assert!(require_hyprland(Some(std::ffi::OsStr::new("v1"))).is_ok());
    }

    #[test]
    fn activewindow_of_nothing_focused_parses_as_none() {
        assert!(matches!(active_window(b"{}\n"), Ok(None)));
        assert!(matches!(active_window(b"{}"), Ok(None)));
        assert!(matches!(active_window(b"{"), Err(IpcError::Malformed(_))));
    }

    #[test]
    #[ignore = "needs a live Hyprland session; run by hand with --ignored"]
    fn manual_monitors_matches_this_host() {
        let result = monitors();
        println!("{result:?}");
        let monitors = result.expect("should be able to read monitors from live Hyprland");
        assert!(
            !monitors.is_empty(),
            "should have at least one monitor on this host"
        );
    }
}
