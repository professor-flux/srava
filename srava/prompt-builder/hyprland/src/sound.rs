//! Two of the freedesktop sound theme's own sounds, played with `pw-play`,
//! spawned and never waited on — the same discipline `srava-macos::sound`
//! uses with `afplay`.

use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use srava_prompt_builder::{Moment, Sounds};
use tracing::debug;

pub const ARMED: &str = "/usr/share/sounds/freedesktop/stereo/dialog-information.oga";
pub const SEALED: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";

#[derive(Debug, Default)]
pub struct HyprlandSound {
    running: Mutex<Vec<Child>>,
}

impl HyprlandSound {
    pub fn new() -> Self {
        Self::default()
    }

    fn reap_finished(&self) {
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        running.retain_mut(|c| c.try_wait().map_or(true, |s| s.is_none()));
    }
}

fn play(path: &'static str) -> Option<Child> {
    Command::new("pw-play")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| debug!(error = %e, "could not play a sound"))
        .ok()
}

impl Sounds for HyprlandSound {
    fn play(&self, moment: Moment) {
        self.reap_finished();
        let path = match moment {
            Moment::Armed => ARMED,
            Moment::Sealed => SEALED,
        };
        if let Some(child) = play(path) {
            self.running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_moment_has_a_sound_of_its_own() {
        assert_ne!(ARMED, SEALED);
    }

    #[test]
    fn spawning_a_player_never_blocks() {
        // A file that is not there, so nothing is heard while tests run.
        let began = std::time::Instant::now();
        drop(play("/nonexistent/srava-test-sound.oga"));
        assert!(began.elapsed() < std::time::Duration::from_millis(200));
    }

    #[test]
    #[ignore = "needs pw-play and this host's sound theme installed"]
    fn the_sounds_the_moments_name_exist_on_this_machine() {
        for path in [ARMED, SEALED] {
            assert!(std::path::Path::new(path).exists(), "{path}");
        }
    }
}
