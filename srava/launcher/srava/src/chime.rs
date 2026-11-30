//! The answer's chime, as one of macOS's own sounds.
//!
//! When a turn chimes is the answer card's (`srava_surface::screens::answer::turns`);
//! which sound it is belongs to the platform, which is chosen here. It is
//! played by the platform crate's player: spawned, never waited on, and
//! silent where it cannot play.

use std::sync::Arc;

use srava_connect::Mute;
use srava_surface::screens::answer::sound::{Moment, SoundSurface};

/// What an answer arriving sounds like. Longer and rounder than a gesture's
/// two, because it is the one that may arrive when nobody is waiting.
const ANSWERED: &str = "Glass";

/// How loud the answer is played, relative to a gesture's two.
///
/// Quieter, because it is the one that arrives unannounced — possibly
/// minutes later, while its asker is doing something else. The edges of a
/// gesture are heard by someone who just pressed a key and is expecting
/// them.
const ANSWERED_VOLUME: f32 = 0.55;

/// The answer card's sound, on macOS.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Chime;

impl SoundSurface for Chime {
    fn sound(&self, moment: Moment) {
        match moment {
            Moment::Answered => srava_macos::sound::play(ANSWERED, ANSWERED_VOLUME),
        }
    }
}

/// The answer's chime, silent with the rest of srava's sounds when a person
/// turns them off.
#[derive(Debug, Clone)]
pub(crate) struct Muted {
    sounds: Arc<Mute>,
}

impl Muted {
    pub(crate) fn new(sounds: Arc<Mute>) -> Self {
        Self { sounds }
    }
}

impl SoundSurface for Muted {
    fn sound(&self, moment: Moment) {
        if self.sounds.is_on() {
            Chime.sound(moment);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer names a sound neither edge of a gesture makes: two moments
    /// that sounded alike would say the same thing at different times.
    #[test]
    fn the_answer_sounds_unlike_either_edge_of_a_gesture() {
        for gesture in [srava_macos::sound::ARMED, srava_macos::sound::SEALED] {
            assert_ne!(ANSWERED, gesture);
        }
    }

    /// The sound the answer names is one the system actually has. A name
    /// that is not a file is silence nobody would notice until they went
    /// looking for a sound that never came.
    #[test]
    fn the_sound_the_answer_names_exists_on_this_machine() {
        let path = srava_macos::sound::sound_file(ANSWERED);
        assert!(
            std::path::Path::new(&path).exists(),
            "{path} is not a sound this machine has"
        );
    }

    /// Sounding the answer returns nothing, blocks on nothing, and panics on
    /// nothing — including on a machine with no audio device.
    #[test]
    fn sounding_the_answer_neither_blocks_nor_panics() {
        Chime.sound(Moment::Answered);
    }
}
