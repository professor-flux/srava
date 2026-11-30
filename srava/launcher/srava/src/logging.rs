//! Logging, with private libraries silenced, and the hook that ends srava on
//! a panic (`launcher/docs/design.md` §3, Life 1; §2, Private words stay out
//! of the log).

/// The dependencies that print what passes through them, and so are never
/// allowed to print at all.
///
/// `whisper.cpp` logs the decoded text of every token through ggml's own
/// channel, which `whisper_rs::install_logging_hooks` redirects into the
/// `log` facade. `agent_client_protocol` logs every JSON-RPC message it
/// dispatches, raw and entire — the agent's replies, and the
/// `_auth/status_update` carrying the signed-in account, its email address
/// and its organisation. Both are matched by prefix, because a crate's
/// modules are its own to rename and a denial naming only the root would
/// stop applying the day one of them logs from a submodule.
pub(crate) const SILENCED: [&str; 2] = ["whisper_rs", "agent_client_protocol"];

/// Whether a target is one of those, and so may never reach the log.
///
/// A prefix match on the crate root, up to a module separator, so that
/// `whisper_rs::ggml_logging_hook` is denied and a crate that merely begins
/// with those letters is not.
pub(crate) fn silenced(target: &str) -> bool {
    SILENCED.iter().any(|denied| {
        target
            .strip_prefix(denied)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
    })
}

/// `RUST_LOG`, or the default if it is unset or does not parse.
///
/// A diagnostic, read here where it is used
/// (`launcher/docs/conventions.md`, Writing).
fn env_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "srava=info,srava_connect=info,srava_surface=info".into())
}

/// The subscriber `install` runs globally, over `writer` — a function so a
/// test can build the whole layered subscriber over a capturing writer and
/// check what a `RUST_LOG` naming a submodule of a silenced target actually
/// reaches, rather than stopping at whether `silenced` answers correctly:
/// `silenced` alone cannot say whether the layer built around it holds.
///
/// `agent_client_protocol` logs every message it dispatches, raw, and
/// `tracing_subscriber` installs a global `log` logger too (its default
/// `tracing-log` feature), so anything a dependency logs becomes reachable
/// the moment a filter admits it — `RUST_LOG=debug`, the obvious thing to
/// set when diagnosing, is enough. Those targets are denied outright.
/// (`srava-speech` builds whisper-rs with no logging backend, so
/// whisper.cpp's text never reaches `log` at all; its denial is a second
/// wall, not the first.)
///
/// The denial is a layer filter rather than an `EnvFilter` directive,
/// because a directive can be outranked. `EnvFilter` resolves by the most
/// specific target that matches, so `add_directive("whisper_rs=off")` is
/// beaten by `RUST_LOG=whisper_rs::ggml_logging_hook=trace`, which names
/// something longer — measured, not assumed. A filter that answers `false`
/// for the target is asked separately and cannot be argued with, so this
/// one holds whatever `RUST_LOG` says.
fn layered<W>(
    filter: tracing_subscriber::EnvFilter,
    writer: W,
) -> impl tracing::Subscriber + Send + Sync + 'static
where
    W: for<'w> tracing_subscriber::fmt::MakeWriter<'w> + Send + Sync + 'static,
{
    use tracing_subscriber::layer::SubscriberExt as _;

    tracing_subscriber::registry()
        .with(tracing_subscriber::filter::filter_fn(|metadata| {
            !silenced(metadata.target())
        }))
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(writer))
}

/// Installs the subscriber, and the hook that ends srava on a panic.
pub(crate) fn install() {
    use tracing_subscriber::util::SubscriberInitExt as _;

    layered(env_filter(), std::io::stderr).init();

    end_on_panic();
}

/// Installs the hook that ends srava on a panic.
///
/// A panic on any thread ends the process. The components and the agent
/// run on threads nothing joins, so a panic there would otherwise leave
/// the windows up over a system that has stopped: alive to look at, dead
/// to use, and indistinguishable from a chord nobody pressed. The message
/// is the default hook's to print; only where it happened is logged.
fn end_on_panic() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(location = ?info.location(), "srava panicked, and is exiting");
        report(info);
        std::process::abort();
    }));
}

#[cfg(test)]
mod tests {
    use super::{SILENCED, silenced};

    /// The two dependencies that print what passes through them. Naming them
    /// here means removing one from `SILENCED` is a failing test rather than
    /// a silent widening of what may be written down.
    #[test]
    fn silenced_the_dependencies_that_print_their_contents_are_denied() {
        assert!(silenced("whisper_rs"), "whisper prints decoded tokens");
        assert!(
            silenced("agent_client_protocol"),
            "the transport prints every message it dispatches"
        );
        assert_eq!(SILENCED.len(), 2, "a denial was added or removed");
    }

    /// The defect this guards against. `EnvFilter` resolves by the most
    /// specific target that matches, so a denial written as a directive is
    /// beaten by a longer target in `RUST_LOG` — `whisper_rs=off` loses to
    /// `RUST_LOG=whisper_rs::ggml_logging_hook=trace`, which is where the
    /// decoded text actually comes from. A prefix test cannot be outranked
    /// that way, and this is the case that says so.
    #[test]
    fn silenced_a_submodule_of_a_denied_crate_too() {
        assert!(silenced("whisper_rs::ggml_logging_hook"));
        assert!(silenced("agent_client_protocol::jsonrpc"));
        assert!(silenced("agent_client_protocol::rpc::inner"));
    }

    /// The denial is a prefix up to a module separator, not a substring: a
    /// crate whose name merely begins with the same letters is a different
    /// crate and keeps its diagnostics.
    #[test]
    fn silenced_only_the_denied_crates_not_those_that_start_the_same() {
        assert!(!silenced("whisper_rs_extra"));
        assert!(!silenced("agent_client_protocol_helpers"));
        assert!(!silenced("srava"));
        assert!(!silenced("srava_surface::present"));
        assert!(!silenced(""));
    }

    /// A capturing `MakeWriter`: every write appends to a shared buffer, so
    /// a test can read what a subscriber actually wrote, rather than only
    /// what `silenced` would answer for the target it was given.
    #[derive(Clone, Default)]
    struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for &Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Captured {
        fn text(&self) -> String {
            String::from_utf8_lossy(
                &self
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            )
            .into_owned()
        }
    }

    /// The subscriber this crate installs, not just the pure function it is
    /// built around. `silenced`'s own tests above call `silenced(&str)`
    /// only, and would stay green whether the denial is `filter_fn`, an
    /// `EnvFilter` directive (`add_directive("whisper_rs=off")`) that a more
    /// specific `RUST_LOG` outranks, or dropped from the layer stack
    /// entirely — none of those is what runs. This builds the real layered
    /// subscriber over a capturing writer, with a `RUST_LOG`-style directive
    /// naming a submodule of a silenced target more specifically than the
    /// crate-root denial, and checks what actually reached the writer.
    #[test]
    fn silenced_a_directive_naming_a_submodule_of_a_silenced_target_still_does_not_reach_the_writer()
     {
        let captured = Captured::default();
        let filter = tracing_subscriber::EnvFilter::new("agent_client_protocol::jsonrpc=trace");
        let subscriber = super::layered(filter, std::sync::Arc::new(captured.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(
                target: "agent_client_protocol::jsonrpc",
                "a person's own words, raw over the wire"
            );
        });
        assert!(
            !captured.text().contains("a person's own words"),
            "the denial was outranked: {}",
            captured.text()
        );
    }

    /// The child of `panic_on_any_thread_ends_the_process`, run by it in a
    /// process of its own. Ignored, because it aborts whatever process runs it.
    #[test]
    #[ignore = "run only as the child of panic_on_any_thread_ends_the_process; it aborts"]
    fn child_a_thread_panics_under_the_hook() {
        super::end_on_panic();
        let fell = std::thread::Builder::new()
            .name("srava-test-panic".into())
            .spawn(|| panic!("a thread fell over"))
            .expect("a thread");
        let _ = fell.join();
        // Reached only if the hook let the process live.
        std::thread::sleep(std::time::Duration::from_millis(200));
    }

    /// A panic on a thread nothing joins ends the whole process, by abort,
    /// after the default message is printed.
    #[cfg(unix)]
    #[test]
    fn panic_on_any_thread_ends_the_process() {
        use std::io::Read as _;
        use std::os::unix::process::ExitStatusExt as _;
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        const SIGABRT: i32 = 6;
        let exe = std::env::current_exe().expect("this test binary");
        // Every wait on a child is bounded (`launcher/docs/conventions.md`,
        // Writing): `Command::output()` waits forever, so this polls with a
        // deadline instead, and kills and reaps the child if it is ever
        // crossed rather than hanging the test suite.
        //
        // Run through a shell that sets its own core limit to zero before
        // `exec`ing the real binary: this crate forbids `unsafe` code, so a
        // `pre_exec` calling `setrlimit` directly is not an option, and
        // `ulimit` inherited across `exec` is the simplest safe means. Left
        // otherwise, `SIGABRT` here would write a core file per test run.
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg(r#"ulimit -c 0; exec "$@""#)
            .arg("sh") // becomes $0; the real command follows as "$@".
            .arg(exe)
            .args([
                "--ignored",
                "--exact",
                "logging::tests::child_a_thread_panics_under_the_hook",
                "--nocapture",
                "--test-threads=1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the child started");

        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            match child.try_wait().expect("the child could be asked") {
                Some(status) => break status,
                None if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                None => {
                    // Killed and reaped rather than left running: a timed-out
                    // wait must not also leave a zombie or an orphan behind.
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("the child did not exit within 10s");
                }
            }
        };
        // `exec` replaces the shell, so this status and stderr are the real
        // binary's; only a few lines of test-harness output are ever
        // written, well under a pipe's buffer, so reading after exit (not
        // concurrently, unlike a capture-sized payload) cannot deadlock.
        let mut stderr = String::new();
        child
            .stderr
            .take()
            .expect("piped")
            .read_to_string(&mut stderr)
            .expect("stderr read");
        assert_eq!(
            status.signal(),
            Some(SIGABRT),
            "the process outlived the panic: {status:?}"
        );
        assert!(
            stderr.contains("a thread fell over"),
            "no default message: {stderr}"
        );
    }
}
