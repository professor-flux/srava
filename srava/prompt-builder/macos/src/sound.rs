//! The moments, as macOS's own sounds, and the player that sounds them.
//!
//! Which sounds these are is this platform's to choose; that the moments
//! are sounded at all is the contract's. They are the system's own, so they
//! are the sounds a person already knows from the rest of the desktop and
//! nothing is bundled.
//!
//! **Spawned, never waited on; reaped by the next.** A sound is played
//! where Prompt Builder handles a press, and waiting for it to finish
//! would hold the next press behind it for as long as the sound lasts.
//! Each sound reaps those that have finished (`try_wait`, which does not
//! wait), so no zombie outlives the next sound.
//!
//! **A sound that cannot play is silent, not loud.** A missing file, a
//! busy device, a machine with no output: none is a reason to interrupt a
//! gesture that is otherwise working.

/// What the screen freezing and the microphone opening sounds like: short
/// and high, so it is over before a person starts speaking into it.
pub const ARMED: &str = "Tink";
/// What the words being taken sounds like.
pub const SEALED: &str = "Pop";

/// Where the system keeps the sound it calls `name`.
pub fn sound_file(name: &str) -> String {
    format!("/System/Library/Sounds/{name}.aiff")
}

/// macOS's own sounds, on a gesture's two moments.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacosSound;

impl MacosSound {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// The two moments a gesture makes (`prompt-builder/docs/design.md` §1,
/// `Moment`).
impl srava_prompt_builder::Sounds for MacosSound {
    fn play(&self, moment: srava_prompt_builder::Moment) {
        match moment {
            srava_prompt_builder::Moment::Armed => play(ARMED, 1.0),
            srava_prompt_builder::Moment::Sealed => play(SEALED, 1.0),
        }
    }
}

use std::io;
use std::process::{Child, Command};

/// Sounds started and not yet reaped.
#[derive(Debug, Default)]
struct Playing(Vec<Child>);

#[cfg_attr(
    all(not(target_os = "macos"), not(test)),
    expect(dead_code, reason = "sounded only on macOS; tested everywhere")
)]
impl Playing {
    /// Reaps every sound that has finished, then starts `command` and keeps
    /// it. Never waits: a sound is started where a press is handled.
    fn start(&mut self, mut command: Command) -> io::Result<()> {
        // `Ok(None)`: still playing. `Ok(Some(_))`: reaped by this call.
        // `Err`: cannot be asked, and holding it would not reap it either.
        self.0
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        self.0.push(command.spawn()?);
        Ok(())
    }
    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.len()
    }
    /// Reaps every sound that has finished, without starting one. A test's
    /// way to wait on a condition instead of a fixed sleep.
    #[cfg(test)]
    fn reap(&mut self) {
        self.0
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
    }
    /// Kills and reaps everything still playing, so a test leaves no
    /// `sleep` child running past it.
    #[cfg(test)]
    fn kill_all(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.0.clear();
    }
}

#[cfg(target_os = "macos")]
static PLAYING: std::sync::Mutex<Playing> = std::sync::Mutex::new(Playing(Vec::new()));

/// Plays the system's sound called `name` at `volume` (1.0 is full): spawns
/// `afplay` and does not wait for it.
#[cfg(target_os = "macos")]
pub fn play(name: &str, volume: f32) {
    use std::process::Stdio;

    let mut command = Command::new("afplay");
    command
        .arg("-v")
        .arg(volume.to_string())
        .arg(sound_file(name))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Each sound reaps those already finished, so at most the sounds still
    // playing, and the last one to finish, are unreaped at any time.
    let started = PLAYING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .start(command);
    if let Err(e) = started {
        // Once per moment, at debug: a machine with no audio would
        // otherwise write a line per gesture edge forever, and nothing here
        // is worth that. The failure is a courtesy not delivered.
        tracing::debug!(error = %e, sound = name, "a moment could not be sounded");
    }
}

/// Every other target: the contract requires the moments, and a platform
/// with no sounds plays nothing and breaks no rule
/// (`prompt-builder/docs/design.md` §2, The platform).
#[cfg(not(target_os = "macos"))]
pub fn play(_name: &str, _volume: f32) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The moments each name a different sound: two edges that sounded
    /// alike would say the same thing at different times.
    #[test]
    fn each_moment_has_a_sound_of_its_own() {
        let names = [ARMED, SEALED];
        for (i, name) in names.iter().enumerate() {
            for (j, other) in names.iter().enumerate() {
                assert_eq!(i == j, name == other, "{name} and {other}");
            }
        }
    }

    /// The sounds this names are the ones the system actually has. A name
    /// that is not a file is silence nobody would notice until they went
    /// looking for a sound that never came.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_sounds_the_moments_name_exist_on_this_machine() {
        for name in [ARMED, SEALED] {
            let path = sound_file(name);
            assert!(
                std::path::Path::new(&path).exists(),
                "{path} is not a sound this machine has"
            );
        }
    }

    /// At this adapter: sounding a moment returns nothing, blocks on
    /// nothing, and panics on nothing — including on a machine with no audio
    /// device, which is what CI is.
    #[test]
    fn sounding_a_moment_neither_blocks_nor_panics() {
        use srava_prompt_builder::{Moment, Sounds as _};

        let sound = MacosSound::new();
        for moment in [Moment::Armed, Moment::Sealed] {
            sound.play(moment);
        }
    }

    /// A finished sound is reaped when the next one starts; one still
    /// playing is kept. Nothing waits: `try_wait` only asks.
    #[test]
    fn a_finished_sound_is_reaped_when_the_next_starts() {
        let mut playing = Playing::default();
        for _ in 0..3 {
            playing.start(Command::new("true")).expect("true runs");
        }
        // `true` exits at once; wait on that instead of a fixed sleep,
        // bounded so a machine too slow to have finished by now fails
        // loudly rather than the test hanging.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            playing.reap();
            if playing.len() == 0 || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(playing.len(), 0, "the three `true`s never finished");
        playing.start(sleeping()).expect("sleep runs");
        assert_eq!(playing.len(), 1, "finished sounds were left unreaped");
        playing.kill_all();
    }

    #[test]
    fn a_sound_that_cannot_start_leaves_the_rest_alone() {
        let mut playing = Playing::default();
        playing.start(sleeping()).expect("sleep runs");
        assert!(playing.start(Command::new("/nonexistent")).is_err());
        assert_eq!(playing.len(), 1);
        playing.kill_all();
    }

    fn sleeping() -> Command {
        let mut c = Command::new("sleep");
        c.arg("5");
        c
    }
}
