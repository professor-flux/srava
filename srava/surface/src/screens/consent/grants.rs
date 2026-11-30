//! Prompt Builder's permission cards: a macOS grant srava is missing, the
//! card that asks for it, and which grant cards go up and come down between
//! two lists of what Prompt Builder lacks.

use srava_prompt_builder::Permission;

use super::{Card, Offered, Subject};

/// A grant srava needs and does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    /// Refused, or never confirmed, at capture.
    Capture,
    /// The chord can no longer be watched.
    Chord,
}

impl Grant {
    /// The grant's name, in the terms its platform uses.
    pub const fn name(self) -> &'static str {
        match self {
            #[cfg(target_os = "macos")]
            Self::Capture => "Screen Recording",
            #[cfg(target_os = "macos")]
            Self::Chord => "Input Monitoring",
            #[cfg(not(target_os = "macos"))]
            Self::Capture => "the screen capture permission",
            #[cfg(not(target_os = "macos"))]
            Self::Chord => "the chord's permission",
        }
    }

    /// Why srava needs it, in the terms a person acts on.
    pub const fn why(self) -> &'static str {
        match self {
            #[cfg(target_os = "macos")]
            Self::Capture => {
                "srava captures the screen you point at when you hold the chord, and \
                 macOS has not allowed it to. Nothing you ask can reach the agent until \
                 it can."
            }
            #[cfg(target_os = "macos")]
            Self::Chord => {
                "srava hears the chord through Input Monitoring, and macOS has not \
                 allowed it. Holding the chord does nothing until it does."
            }
            #[cfg(not(target_os = "macos"))]
            Self::Capture => {
                "srava could not capture the screen you point at when you held the \
                 chord. Nothing you ask can reach the agent until it can."
            }
            #[cfg(not(target_os = "macos"))]
            Self::Chord => {
                "srava can no longer hear the chord. Holding it does nothing until \
                 this is fixed."
            }
        }
    }

    /// The settings pane that grants it, if this platform has one to send a
    /// person to.
    pub const fn pane(self) -> Option<&'static str> {
        #[cfg(target_os = "macos")]
        {
            Some(match self {
                Self::Capture => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
                }
                Self::Chord => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
                }
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }
}

/// The grant card's way to Settings.
pub const OPEN_SETTINGS: &str = "open";
/// And its way to put it off.
pub const NOT_NOW: &str = "later";

/// The card srava shows for a grant it is missing.
///
/// This does not replace the operating system's own consent dialog, and
/// nothing can: that is drawn by another process, on purpose, because a
/// consent dialog an application could restyle is one it could forge. It
/// owns the moment before — a person learns what is needed and why, and
/// reaches the system dialog by choosing to.
pub fn grant_card(grant: Grant) -> Card {
    let mut choices = Vec::new();
    if grant.pane().is_some() {
        choices.push(Offered {
            id: OPEN_SETTINGS.to_owned(),
            label: "Open Settings".to_owned(),
            primary: true,
        });
    }
    choices.push(Offered {
        id: NOT_NOW.to_owned(),
        label: "Not now".to_owned(),
        primary: grant.pane().is_none(),
    });
    Card {
        session: None,
        subject: Subject::Permission(grant.name().to_owned()),
        explanation: Some(grant.why().to_owned()),
        declines: Some(NOT_NOW.to_owned()),
        choices,
    }
}

/// The grant for a permission Prompt Builder lacks.
pub const fn grant_of(permission: Permission) -> Grant {
    match permission {
        Permission::Capture => Grant::Capture,
        Permission::Chord => Grant::Chord,
    }
}

/// The permission a grant card stands for.
pub const fn permission_of(grant: Grant) -> Permission {
    match grant {
        Grant::Capture => Permission::Capture,
        Grant::Chord => Permission::Chord,
    }
}

/// The cards to raise and the cards to take down, between two lists Prompt
/// Builder showed. Every permission shown lacking is raised: Prompt Builder
/// shows the list again each time one is found lacking, so a card the
/// person put away comes back then, and one still standing is not doubled
/// (`Stack::missing`). A card comes down once its permission stops lacking.
pub fn raised_and_cleared(
    before: &[Permission],
    now: &[Permission],
) -> (Vec<Permission>, Vec<Permission>) {
    (
        now.to_vec(),
        before
            .iter()
            .copied()
            .filter(|p| !now.contains(p))
            .collect(),
    )
}

/// Something that can put a missing grant in front of a person.
///
/// Beside `AskSurface`, not through it: this is srava asking on its own
/// behalf, and neither the agent nor the core has a question standing.
pub trait Grants: Send + Sync {
    fn missing(&self, grant: Grant);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn a_missing_grant_is_named_and_offers_the_way_to_it() {
        let card = grant_card(Grant::Capture);
        assert_eq!(
            card.subject,
            Subject::Permission("Screen Recording".to_owned())
        );
        assert!(card.explanation.is_some(), "it says why");
        let offered: Vec<_> = card
            .choices
            .iter()
            .map(|choice| (choice.id.as_str(), choice.primary))
            .collect();
        assert_eq!(offered, [(OPEN_SETTINGS, true), (NOT_NOW, false)]);
        assert_eq!(card.declines.as_deref(), Some(NOT_NOW), "Escape is not now");
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_grant_with_nowhere_to_send_someone_offers_only_not_now() {
        let card = grant_card(Grant::Capture);
        assert_eq!(card.choices.len(), 1);
        assert_eq!(card.choices[0].id, NOT_NOW);
        assert!(
            card.choices[0].primary,
            "the only choice is the primary one"
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_grant_with_a_pane_offers_open_settings_first() {
        let card = grant_card(Grant::Capture);
        assert_eq!(card.choices.len(), 2);
        assert_eq!(card.choices[0].id, OPEN_SETTINGS);
        assert!(card.choices[0].primary);
    }

    /// Every permission shown lacking has its card raised — again, if the
    /// person put it away and it was found lacking once more — and a card
    /// comes down once its permission stops lacking
    /// (`prompt-builder/docs/design.md` §1).
    #[test]
    fn a_lacking_permission_is_raised_each_time_it_is_shown_and_cleared_once() {
        use srava_prompt_builder::Permission::{Capture, Chord};
        assert_eq!(raised_and_cleared(&[], &[Capture]), (vec![Capture], vec![]));
        assert_eq!(
            raised_and_cleared(&[Capture], &[Capture]),
            (vec![Capture], vec![])
        );
        assert_eq!(
            raised_and_cleared(&[Capture], &[Chord]),
            (vec![Chord], vec![Capture])
        );
        assert_eq!(raised_and_cleared(&[Capture], &[]), (vec![], vec![Capture]));
    }
}
