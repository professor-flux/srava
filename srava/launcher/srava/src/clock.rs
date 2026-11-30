//! Time passing: Prompt Builder's `Clock`, the one adapter that needs
//! nothing but time.
//!
//! It lives in Launcher's main, which gives Prompt Builder its ports,
//! rather than in a platform crate: a wait is not a thing outside the
//! process (`launcher/docs/design.md` §3, Connecting).
//!
//! Prompt Builder reads no clock, and this is why: elapsed time arrives as an
//! input like any other, so a test can say a duration passed without one
//! passing (`prompt-builder/docs/design.md` §2, Deterministic).

use std::thread;
use std::time::Duration;

/// Waits measured by a thread that sleeps.
///
/// A thread per wait is the right shape here despite sounding wasteful: a
/// wait is armed a few times per gesture, lives for a second or a few, and
/// the alternative is a timer wheel or a reactor for a thing that happens as
/// often as a person speaks.
#[derive(Debug, Default)]
pub(crate) struct Waiting;

impl Waiting {
    pub(crate) const fn new() -> Self {
        Self
    }
}

/// Prompt Builder's clock: every wait fires once, and none replaces
/// another. Which wait still matters is Prompt Builder's to decide, by the
/// gesture each names.
impl srava_prompt_builder::Clock for Waiting {
    fn after(&self, wait: Duration, then: srava_prompt_builder::Emit<()>) {
        let spawned = thread::Builder::new()
            .name("srava-clock".into())
            .spawn(move || {
                thread::sleep(wait);
                then(());
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "a wait could not be started");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Instant;

    use super::*;

    /// Prompt Builder's clock: two waits both fire, the shorter first, and
    /// neither replaces the other (`srava_prompt_builder::Clock`).
    #[test]
    fn every_wait_fires_once_and_none_replaces_another() {
        let clock = Waiting::new();
        let heard: Arc<Mutex<Vec<&'static str>>> = Arc::default();
        let wait = |name: &'static str| -> srava_prompt_builder::Emit<()> {
            let heard = Arc::clone(&heard);
            Arc::new(move |()| {
                heard
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(name);
            })
        };

        srava_prompt_builder::Clock::after(&clock, Duration::from_millis(120), wait("long"));
        srava_prompt_builder::Clock::after(&clock, Duration::from_millis(10), wait("short"));

        let deadline = Instant::now() + Duration::from_secs(5);
        while heard.lock().unwrap_or_else(PoisonError::into_inner).len() < 2
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(50));
        assert_eq!(
            *heard.lock().unwrap_or_else(PoisonError::into_inner),
            ["short", "long"]
        );
    }
}
