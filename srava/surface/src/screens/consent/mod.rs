//! The consent card: a question the agent asked, and a person's answer.
//!
//! This module holds no window. Rendering is behind [`questions::Present`],
//! so every rule in [`questions`] and [`grants`] is reachable with no screen
//! present — which is the only reason any of it can be tested at all.

pub mod grants;
pub mod questions;
pub mod stack;

use core::fmt;

/// What a consent card asks about.
///
/// Two kinds, not interchangeable: a command is machine text, shown
/// character for character in a monospaced face and never shortened; a
/// permission's name is prose, in the heading's face. Rendering either as
/// the other is how a shell command ends up proportional, or a sentence in
/// monospace.
#[derive(Clone, PartialEq, Eq)]
pub enum Subject {
    Command(String),
    Permission(String),
}

impl Subject {
    /// The card's heading, which names which kind of question this is. "Srava
    /// needs permission" over the words "Screen Recording" would read as srava
    /// asking to record rather than asking to be allowed to. A permission's
    /// heading names the system that grants it, and only macOS is named.
    pub const fn heading(&self) -> &'static str {
        match self {
            Self::Command(_) => "Srava needs permission",
            #[cfg(target_os = "macos")]
            Self::Permission(_) => "Srava needs a macOS permission",
            #[cfg(not(target_os = "macos"))]
            Self::Permission(_) => "Srava needs a system permission",
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Command(text) | Self::Permission(text) => text,
        }
    }
}

/// The kind and never the text: a command is agent-authored.
impl fmt::Debug for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(_) => f.write_str("Command"),
            Self::Permission(_) => f.write_str("Permission"),
        }
    }
}

/// One choice on a card.
#[derive(Clone, PartialEq, Eq)]
pub struct Offered {
    /// Sent back untouched.
    pub id: String,
    pub label: String,
    /// Whether this is drawn as the filled button — the first way to allow,
    /// by kind.
    pub primary: bool,
}

impl fmt::Debug for Offered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Offered")
            .field("primary", &self.primary)
            .finish_non_exhaustive()
    }
}

/// A consent card, as values.
#[derive(Clone, PartialEq, Eq)]
pub struct Card {
    /// The session that asks, as a person calls it (`names`), for an
    /// agent's question; `None` for a card srava asks on its own behalf.
    pub session: Option<String>,
    pub subject: Subject,
    /// Never whitespace: `None` draws no row at all.
    pub explanation: Option<String>,
    /// Exactly what was offered, in its order.
    pub choices: Vec<Offered>,
    /// The id Escape answers with — the first way to decline, by kind — or
    /// `None` when nothing offered declines, in which case Escape does
    /// nothing.
    pub declines: Option<String>,
}

impl fmt::Debug for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Card")
            .field("session", &self.session.is_some())
            .field("subject", &self.subject)
            .field("explanation", &self.explanation.is_some())
            .field("choices", &self.choices)
            .field("declines", &self.declines.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_kinds_of_subject_have_two_headings() {
        assert_eq!(
            Subject::Command(String::new()).heading(),
            "Srava needs permission"
        );
        #[cfg(target_os = "macos")]
        assert_eq!(
            Subject::Permission(String::new()).heading(),
            "Srava needs a macOS permission"
        );
        #[cfg(not(target_os = "macos"))]
        assert_eq!(
            Subject::Permission(String::new()).heading(),
            "Srava needs a system permission"
        );
    }

    /// The words that name a session never reach `Debug`, only that a name
    /// (or a decline) is held at all.
    #[test]
    fn private_a_card_never_prints_the_words_that_name_its_session() {
        let card = Card {
            session: Some("PRIVATE".to_owned()),
            subject: Subject::Command(String::new()),
            explanation: None,
            choices: Vec::new(),
            declines: Some("PRIVATE".to_owned()),
        };
        assert!(!format!("{card:?}").contains("PRIVATE"));
    }

    /// An offered choice's id is sent back untouched, and never printed.
    #[test]
    fn private_an_offered_choice_never_prints_its_id() {
        let offered = Offered {
            id: "PRIVATE".to_owned(),
            label: String::new(),
            primary: false,
        };
        assert!(!format!("{offered:?}").contains("PRIVATE"));
    }
}
