//! The chords: which modifiers a platform can watch, and the pair a person picks.

use std::collections::BTreeSet;
use std::fmt;

use crate::Refusal;

/// The platform whose chord table applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Macos,
    Hyprland,
}

impl Platform {
    /// The platform this build runs on, when srava has a table for it.
    #[must_use]
    pub const fn current() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Macos)
        } else if cfg!(target_os = "linux") {
            Some(Self::Hyprland)
        } else {
            None
        }
    }

    /// What this platform can watch.
    #[must_use]
    pub const fn modifiers(self) -> &'static [Modifier] {
        match self {
            Self::Macos => &[
                Modifier::Ctrl,
                Modifier::Alt,
                Modifier::Shift,
                Modifier::Super,
                Modifier::Fn,
            ],
            Self::Hyprland => &[
                Modifier::Ctrl,
                Modifier::Alt,
                Modifier::Shift,
                Modifier::Super,
            ],
        }
    }

    /// The fewest and the most modifiers a chord holds here.
    #[must_use]
    pub const fn chord_size(self) -> (usize, usize) {
        match self {
            Self::Macos => (1, 4),
            Self::Hyprland => (2, 2),
        }
    }
}

/// A key held down for a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
    Fn,
}

impl Modifier {
    /// The word the file and the macOS helper use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ctrl => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Super => "super",
            Self::Fn => "fn",
        }
    }

    fn parse(word: &str) -> Result<Self, Refusal> {
        match word.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Ok(Self::Ctrl),
            "alt" | "option" => Ok(Self::Alt),
            "shift" => Ok(Self::Shift),
            "super" | "cmd" | "command" => Ok(Self::Super),
            "fn" | "function" => Ok(Self::Fn),
            other => Err(Refusal::UnknownModifier(other.to_owned())),
        }
    }
}

/// A set of modifiers this platform can watch; built only by `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord(BTreeSet<Modifier>);

impl Chord {
    /// # Errors
    /// `NoModifier` for none; `NotOnThisPlatform` for a modifier or a count
    /// outside the platform's table.
    pub fn new(
        platform: Platform,
        modifiers: impl IntoIterator<Item = Modifier>,
    ) -> Result<Self, Refusal> {
        let set: BTreeSet<Modifier> = modifiers.into_iter().collect();
        if set.is_empty() {
            return Err(Refusal::NoModifier);
        }
        let (least, most) = platform.chord_size();
        let known = set.iter().all(|m| platform.modifiers().contains(m));
        if !known || set.len() < least || set.len() > most {
            return Err(Refusal::NotOnThisPlatform);
        }
        Ok(Self(set))
    }

    /// Reads `"ctrl+alt"`, in any order and case.
    ///
    /// # Errors
    /// `UnknownModifier` for a word that is none; else as [`Chord::new`].
    pub fn parse(platform: Platform, text: &str) -> Result<Self, Refusal> {
        let modifiers = text
            .split('+')
            .filter(|word| !word.trim().is_empty())
            .map(Modifier::parse)
            .collect::<Result<Vec<_>, _>>()?;
        Self::new(platform, modifiers)
    }

    pub fn modifiers(&self) -> impl Iterator<Item = Modifier> + '_ {
        self.0.iter().copied()
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words: Vec<&str> = self.0.iter().map(|m| m.as_str()).collect();
        f.write_str(&words.join("+"))
    }
}

/// The two chords; never equal, by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chords {
    speak: Chord,
    write: Chord,
}

impl Chords {
    /// # Errors
    /// `SameChords` when both are the same.
    pub fn new(speak: Chord, write: Chord) -> Result<Self, Refusal> {
        if speak == write {
            return Err(Refusal::SameChords);
        }
        Ok(Self { speak, write })
    }

    #[must_use]
    pub const fn speak(&self) -> &Chord {
        &self.speak
    }

    /// Shown to people as "type".
    #[must_use]
    pub const fn write(&self) -> &Chord {
        &self.write
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_outside_the_platform_table_is_refused() {
        use Modifier::*;
        assert_eq!(
            Chord::new(Platform::Hyprland, [Fn, Ctrl]),
            Err(Refusal::NotOnThisPlatform)
        );
        assert_eq!(
            Chord::new(Platform::Hyprland, [Ctrl]),
            Err(Refusal::NotOnThisPlatform),
            "Linux takes a pair"
        );
        assert_eq!(
            Chord::new(Platform::Hyprland, [Ctrl, Alt, Shift]),
            Err(Refusal::NotOnThisPlatform)
        );
        assert_eq!(Chord::new(Platform::Macos, []), Err(Refusal::NoModifier));
        assert!(Chord::new(Platform::Macos, [Fn]).is_ok());
        assert!(Chord::new(Platform::Macos, [Ctrl, Alt, Shift, Super]).is_ok());
        assert!(Chord::new(Platform::Hyprland, [Super, Alt]).is_ok());
    }

    #[test]
    fn a_chord_is_read_in_any_order_and_case_and_written_in_the_fixed_one() {
        let chord = Chord::parse(Platform::Macos, "shift + FN").expect("a chord");
        assert_eq!(chord.to_string(), "shift+fn");
        assert_eq!(
            Chord::parse(Platform::Macos, "ctrl+hyper"),
            Err(Refusal::UnknownModifier("hyper".into()))
        );
    }

    /// The macOS defaults are such a pair: which of the two is meant when
    /// both are held is not this crate's to decide.
    #[test]
    fn one_chord_may_hold_the_others_modifiers() {
        let speak = Chord::parse(Platform::Macos, "fn").expect("a chord");
        let write = Chord::parse(Platform::Macos, "fn+shift").expect("a chord");
        assert!(Chords::new(speak, write).is_ok());
    }

    #[test]
    fn equal_chords_are_refused() {
        let fn_ = Chord::parse(Platform::Macos, "fn").expect("a chord");
        assert_eq!(Chords::new(fn_.clone(), fn_), Err(Refusal::SameChords));
    }
}
