//! Subprocess helpers with no port, no platform and no device: shared by
//! every platform crate that runs a helper process and must not let it
//! wedge the runtime that is waiting on it.
//!
//! Running the helper with a deadline, and draining both pipes while it runs.
//!
//! `Command::output()` waits forever. The runtime dispatches a capture from
//! its own loop, so a helper that never exits takes the whole system with it —
//! no chord, no microphone, no feedback, for as long as the wedge lasts. That
//! is not hypothetical: a capture has taken `ms=45020` against a normal tenth
//! of a second, and ended only because the helper was killed by hand.
//!
//! **Both pipes are drained on their own threads, and that is the part that is
//! easy to get wrong.** A capture is around half a megabyte and a pipe buffer
//! holds far less, so a parent that waited for exit before reading would
//! deadlock against a child that cannot finish writing — this function would
//! cause exactly the wedge it exists to end.

#![forbid(unsafe_code)]

use std::io::Read;
use std::process::{Child, Output};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How long a helper may take before it is treated as wedged.
///
/// Five seconds against a measured 94–139 ms across ten consecutive captures:
/// roughly forty times the slowest observed run, so it cannot fire for a
/// merely slow machine, and short enough that a person who pressed the chord
/// still remembers asking when the failure arrives.
pub const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum Wedged {
    /// It ran past the deadline and was killed.
    #[error("it stopped responding and was killed after {TIMEOUT:?}")]
    TimedOut,
    /// It could not be waited on at all.
    #[error("it could not be waited on")]
    Lost(#[source] std::io::Error),
}

/// Waits for `child`, draining both pipes, and kills it after `timeout`.
///
/// A timed-out child is killed **and reaped**. A killed child that is never
/// waited on stays a zombie, and one would accumulate per gesture for as long
/// as srava runs. A child is reaped on every path out of this function.
///
/// # Errors
///
/// Returns [`Wedged::TimedOut`] if `child` is still running after `timeout`
/// (it is killed and reaped before returning), or [`Wedged::Lost`] if `child`
/// could not be waited on at all (the underlying `wait`/`try_wait` call
/// itself failed).
pub fn wait_bounded(mut child: Child, timeout: Duration) -> Result<Output, Wedged> {
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();

    let (out_tx, out_rx) = mpsc::channel();
    let out_thread = match thread::Builder::new()
        .name("srava-helper-out".into())
        .spawn(move || {
            let mut buffer = Vec::new();
            if let Some(pipe) = stdout.as_mut() {
                let _ = pipe.read_to_end(&mut buffer);
            }
            let _ = out_tx.send(buffer);
        }) {
        Ok(thread) => thread,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Wedged::Lost(e));
        }
    };

    let (err_tx, err_rx) = mpsc::channel();
    let err_thread = match thread::Builder::new()
        .name("srava-helper-err".into())
        .spawn(move || {
            let mut buffer = Vec::new();
            if let Some(pipe) = stderr.as_mut() {
                let _ = pipe.read_to_end(&mut buffer);
            }
            let _ = err_tx.send(buffer);
        }) {
        Ok(thread) => thread,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Wedged::Lost(e));
        }
    };

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    // Reap it, or it lingers as a zombie.
                    let _ = child.wait();
                    return Err(Wedged::TimedOut);
                }
                // Short enough that the deadline is honoured closely, long
                // enough that this is not a spin.
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Wedged::Lost(e));
            }
        }
    };

    // Bounded too: something the helper started can hold its pipes open
    // after it exits. One deadline for both, so the drain waits at most
    // `timeout` in all rather than once per pipe.
    let drained = Instant::now() + timeout;
    let stdout = out_rx
        .recv_timeout(drained.saturating_duration_since(Instant::now()))
        .map_err(|_| Wedged::TimedOut)?;
    let stderr = err_rx
        .recv_timeout(drained.saturating_duration_since(Instant::now()))
        .map_err(|_| Wedged::TimedOut)?;
    let _ = out_thread.join();
    let _ = err_thread.join();

    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

// Unix only: every test drives a child through `/bin/sh`.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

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

    #[test]
    fn what_the_child_wrote_comes_back() {
        let output = wait_bounded(sh("printf hello; printf oops >&2"), TIMEOUT).expect("it exited");
        assert!(output.status.success());
        assert_eq!(output.stdout, b"hello");
        assert_eq!(output.stderr, b"oops");
    }

    #[test]
    fn an_exit_code_survives() {
        let output = wait_bounded(sh("exit 2"), TIMEOUT).expect("it exited");
        assert_eq!(output.status.code(), Some(2));
    }

    /// The deadlock this function exists to avoid. Half a megabyte is far
    /// more than a pipe buffer holds, so a parent that waited before reading
    /// would hang here — and a real capture is about this size.
    #[test]
    fn a_capture_sized_payload_does_not_deadlock() {
        let output = wait_bounded(sh("dd if=/dev/zero bs=1024 count=512 2>/dev/null"), TIMEOUT)
            .expect("it exited");
        assert_eq!(output.stdout.len(), 512 * 1024);
    }

    /// Both pipes at once, because draining only one is the version of this
    /// bug that survives a single-pipe test.
    #[test]
    fn a_large_payload_on_both_pipes_does_not_deadlock() {
        let output = wait_bounded(
            sh("dd if=/dev/zero bs=1024 count=256 2>/dev/null; \
                dd if=/dev/zero bs=1024 count=256 of=/dev/stderr 2>/dev/null"),
            TIMEOUT,
        )
        .expect("it exited");
        assert_eq!(output.stdout.len(), 256 * 1024);
    }

    #[test]
    fn a_wedged_helper_is_killed_rather_than_waited_on() {
        let began = Instant::now();
        let result = wait_bounded(sh("sleep 30"), Duration::from_millis(200));
        assert!(matches!(result, Err(Wedged::TimedOut)));
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "the deadline was not honoured: {:?}",
            began.elapsed()
        );
    }

    /// A helper that exits while something it started still holds its
    /// pipes: the exit is seen, and the drain is not waited on past the
    /// deadline.
    #[test]
    fn a_pipe_held_open_past_the_helpers_exit_is_not_waited_on() {
        let began = Instant::now();
        let result = wait_bounded(sh("sleep 4 & printf x"), Duration::from_millis(200));
        assert!(matches!(result, Err(Wedged::TimedOut)), "{result:?}");
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    }

    /// Both pipes share one wait after the exit: a stdout that closes just
    /// inside it does not start a second, full wait for stderr.
    #[test]
    fn the_drain_after_exit_waits_once_for_both_pipes() {
        let began = Instant::now();
        let result = wait_bounded(
            sh("(sleep 0.7; exec 1>&-; sleep 4) & printf x"),
            Duration::from_secs(1),
        );
        assert!(matches!(result, Err(Wedged::TimedOut)), "{result:?}");
        // A generous margin over the 1 s deadline, as the other timed-out
        // cases above use over their own (200 ms to 2 s): a fixed margin
        // close to the deadline is the flake this guards nothing against.
        // What it must not do is wait anywhere near the inner `sleep 4`.
        assert!(
            began.elapsed() < Duration::from_secs(3),
            "waited past one deadline: {:?}",
            began.elapsed()
        );
    }
}
