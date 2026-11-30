//! The settings window: what the page is offered, and what it may name.
//!
//! The page toggles modifiers and types a folder or a command; what it sends
//! is words. Whether the words make a chord this computer can watch, or an
//! absolute folder, is Settings' to say (`srava_settings`), so words that do
//! not make one are refused on the page and never forwarded.

use std::path::PathBuf;

use srava_settings::{Choices, Chord, Folder, Microphone, Platform, Refusal};

/// The chord the page's modifier words name on `platform` (none: this
/// computer has no chord table).
///
/// # Errors
/// Whatever `Chord::parse` refuses; `NotOnThisPlatform` when there is no
/// platform.
pub(crate) fn chord(platform: Option<Platform>, words: &[String]) -> Result<Chord, Refusal> {
    let platform = platform.ok_or(Refusal::NotOnThisPlatform)?;
    Chord::parse(platform, &words.join("+"))
}

/// The folder the page names.
///
/// # Errors
/// `RelativeFolder` for a path that is not absolute.
pub(crate) fn folder(path: &str) -> Result<Folder, Refusal> {
    Folder::new(PathBuf::from(path))
}

/// A microphone as the page lists it. No `Debug`: a device name is a
/// person's.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) name: String,
    /// Chosen, and not among the microphones present now.
    pub(crate) missing: bool,
}

/// The microphones the page lists: those present now, and a saved one that is
/// not, marked missing. The system default is not listed; the page always
/// offers it.
pub(crate) fn listed(choices: &Choices, saved: &Microphone) -> Vec<Listed> {
    let mut all: Vec<Listed> = choices
        .microphones
        .iter()
        .filter_map(|mic| match mic {
            Microphone::SystemDefault => None,
            Microphone::Named { id, name } => Some(Listed {
                id: id.clone(),
                name: name.clone(),
                missing: false,
            }),
        })
        .collect();
    if let Microphone::Named { id, name } = saved
        && !all.iter().any(|mic| mic.id == *id)
    {
        all.push(Listed {
            id: id.clone(),
            name: name.clone(),
            missing: true,
        });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(id: &str) -> Microphone {
        Microphone::Named {
            id: id.into(),
            name: format!("mic {id}"),
        }
    }

    fn choices(microphones: Vec<Microphone>) -> Choices {
        Choices {
            modifiers: Vec::new(),
            chord_size: (1, 4),
            microphones,
        }
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_chord_this_platform_cannot_watch_is_refused() {
        assert_eq!(
            chord(Some(Platform::Hyprland), &words(&["fn", "ctrl"])).map(|c| c.to_string()),
            Err(Refusal::NotOnThisPlatform)
        );
        assert_eq!(
            chord(Some(Platform::Hyprland), &words(&["ctrl"])).map(|c| c.to_string()),
            Err(Refusal::NotOnThisPlatform)
        );
        assert_eq!(
            chord(Some(Platform::Macos), &words(&[])).map(|c| c.to_string()),
            Err(Refusal::NoModifier)
        );
        assert_eq!(
            chord(Some(Platform::Macos), &words(&["hyper"])).map(|c| c.to_string()),
            Err(Refusal::UnknownModifier("hyper".into()))
        );
        assert_eq!(
            chord(None, &words(&["ctrl"])).map(|c| c.to_string()),
            Err(Refusal::NotOnThisPlatform)
        );
        assert_eq!(
            chord(Some(Platform::Macos), &words(&["shift", "fn"])).map(|c| c.to_string()),
            Ok("shift+fn".to_owned())
        );
    }

    #[test]
    fn a_relative_folder_the_page_names_is_refused() {
        assert_eq!(folder("work").map(|_| ()), Err(Refusal::RelativeFolder));
    }

    #[test]
    fn a_saved_microphone_that_is_gone_is_listed_as_missing() {
        let present = choices(vec![Microphone::SystemDefault, named("a")]);
        let listing = listed(&present, &named("b"));
        assert_eq!(
            listing
                .iter()
                .map(|m| (m.id.as_str(), m.missing))
                .collect::<Vec<_>>(),
            [("a", false), ("b", true)]
        );
        let kept = listed(&present, &named("a"));
        assert_eq!(kept.len(), 1, "a present microphone is listed once");
        assert!(!kept[0].missing);
        assert_eq!(listed(&present, &Microphone::SystemDefault).len(), 1);
    }
}
