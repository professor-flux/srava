//! Running the person's edits to their settings off the main thread, in the
//! order they were made (`launcher/docs/design.md` §3, Threads).
//!
//! An edit saves the file, may list the microphones, and is then applied to
//! the running parts: Hyprland's binds, a helper for each chord, a new agent.
//! Each of those waits, and none may wait on the main thread, which is the
//! windowing system's. One thread takes every edit, whichever window or
//! callback made it (the folder picker answers on a thread of its own), so
//! two edits can neither overlap nor be applied out of order.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use srava_settings::{Edit, Emit, Page, SettingsScreen};

/// The settings screen, with its edits handed to the `srava-settings` thread.
/// What the store shows goes straight to the screen.
pub(crate) struct OnItsOwnThread {
    screen: Arc<dyn SettingsScreen>,
}

impl OnItsOwnThread {
    pub(crate) fn new(screen: Arc<dyn SettingsScreen>) -> Arc<Self> {
        Arc::new(Self { screen })
    }
}

impl SettingsScreen for OnItsOwnThread {
    /// The screen's edits are only queued here; the thread runs them through
    /// `emit`, one at a time.
    fn start(&self, emit: Emit<Edit>) {
        let (queue, edits) = mpsc::channel::<Edit>();
        let run = {
            let emit = Arc::clone(&emit);
            move || {
                for edit in edits {
                    emit(edit);
                }
            }
        };
        match thread::Builder::new()
            .name("srava-settings".into())
            .spawn(run)
        {
            Ok(_) => self.screen.start(Arc::new(move |edit| {
                // The thread ends only once the screen, holding `queue`, is
                // gone.
                let _ = queue.send(edit);
            })),
            Err(e) => {
                // Settings still work, on whichever thread the page calls
                // from: a page that changes nothing would be worse.
                tracing::error!(error = %e, "the settings thread could not be started");
                self.screen.start(emit);
            }
        }
    }

    fn show(&self, page: Page) {
        self.screen.show(page);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::PoisonError;
    use std::time::Duration;

    use srava_settings::Value;

    use super::*;

    /// A screen that lets the test press its buttons.
    #[derive(Default)]
    struct Buttons(Mutex<Option<Emit<Edit>>>);

    impl Buttons {
        fn press(&self, edit: Edit) {
            let queue = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
                .expect("started");
            queue(edit);
        }
    }

    impl SettingsScreen for Buttons {
        fn start(&self, emit: Emit<Edit>) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
        }
        fn show(&self, _: Page) {}
    }

    /// Where an edit ran, and what it was.
    type Ran = (Option<String>, thread::ThreadId, Edit);

    /// The screen, and what the store's edit callback sees.
    fn started() -> (Arc<Buttons>, mpsc::Receiver<Ran>) {
        let buttons = Arc::new(Buttons::default());
        let wrapped = OnItsOwnThread::new(Arc::clone(&buttons) as Arc<dyn SettingsScreen>);
        let (seen, arrived) = mpsc::channel();
        wrapped.start(Arc::new(move |edit| {
            let here = thread::current();
            let _ = seen.send((here.name().map(str::to_owned), here.id(), edit));
        }));
        (buttons, arrived)
    }

    #[test]
    fn an_edit_runs_on_the_settings_thread_not_the_one_that_made_it() {
        let (buttons, arrived) = started();

        buttons.press(Edit::Open);

        let (name, id, _) = arrived
            .recv_timeout(Duration::from_secs(5))
            .expect("the edit ran");
        assert_eq!(name.as_deref(), Some("srava-settings"));
        assert_ne!(id, thread::current().id(), "it ran on the caller's thread");
    }

    #[test]
    fn edits_from_different_threads_run_in_the_order_they_were_queued() {
        let (buttons, arrived) = started();

        buttons.press(Edit::Set(Value::Sounds(true)));
        let other = Arc::clone(&buttons);
        thread::Builder::new()
            .name("srava-test-picker".into())
            .spawn(move || other.press(Edit::Set(Value::Sounds(false))))
            .expect("a thread")
            .join()
            .expect("the picker ran");
        buttons.press(Edit::Open);

        let got: Vec<Edit> = (0..3)
            .map(|_| arrived.recv_timeout(Duration::from_secs(5)).expect("ran").2)
            .collect();
        assert_eq!(
            got,
            vec![
                Edit::Set(Value::Sounds(true)),
                Edit::Set(Value::Sounds(false)),
                Edit::Open
            ]
        );
    }
}
