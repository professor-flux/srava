//! Prompt Builder's `TypingScreen`, against a real field in the answer card.
//!
//! What typing means is Prompt Builder's (`prompt-builder/docs/design.md`
//! §1). This holds where it is: opening the field with the text Prompt
//! Builder shows, closing it when it shows it closed, and reporting what
//! the page says a person did in it.
//!
//! **The field follows `Field::Open(text)` without moving the cursor.**
//! Prompt Builder shows back every change a person types; that echo is the
//! text the page already holds, and is not sent, since rewriting a field
//! moves the cursor in it. A delayed echo of text a later report has
//! already overtaken is dropped the same way, rather than moving the cursor
//! back to stale text (`follow`). Only text the page does not hold —
//! cleared, or filled — is sent.
//!
//! **The field opens itself, and the answer card holds the keyboard while
//! it is up.** Each card is a real `NSPanel` with `.nonactivatingPanel`, so
//! the field is typed into directly while the app in front stays
//! frontmost. The chord is unaffected: it watches a listen-only session tap
//! in another process, which sees every modifier edge whether or not a
//! surface holds the keyboard.

use std::sync::{Arc, Mutex, PoisonError};

use crate::surfaces::answer::AnswerPresent;

/// What the field on the page is told, given what it holds.
#[derive(Clone, PartialEq, Eq)]
enum Follow {
    /// It already shows this, or the echo no longer matches what is held:
    /// nothing is sent either way (`follow`).
    Nothing,
    /// Open it, holding this.
    Open(String),
    Close,
}

/// The length, never the text a person typed.
impl std::fmt::Debug for Follow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nothing => f.write_str("Nothing"),
            Self::Open(text) => f.debug_tuple("Open").field(&text.chars().count()).finish(),
            Self::Close => f.write_str("Close"),
        }
    }
}

/// What the page is told when Prompt Builder shows `field`, while the page
/// holds `page` — `None` when the field is closed.
///
/// Once open, Prompt Builder only ever echoes text this field itself last
/// reported: it never originates text of its own. So text that differs from
/// what is held is never fresher — it is a delayed echo of a report a later
/// one has already overtaken — and is dropped rather than written back,
/// which would move the cursor to stale text. `start` resets `page` to
/// `None` for each new written gesture, so a value left over from one
/// gesture is never mistaken for an echo in the next.
fn follow(page: Option<&str>, field: &srava_prompt_builder::Field) -> Follow {
    match (page, field) {
        (None, srava_prompt_builder::Field::Open(text)) => Follow::Open(text.as_str().to_owned()),
        (Some(_), srava_prompt_builder::Field::Closed) => Follow::Close,
        (Some(_), srava_prompt_builder::Field::Open(_))
        | (None, srava_prompt_builder::Field::Closed) => Follow::Nothing,
    }
}

/// Prompt Builder's `TypingScreen`, as the field in the answer card.
///
/// Reports what the page says a person did in the field, and opens,
/// rewrites or closes the field as Prompt Builder shows it.
pub(crate) struct TypingField {
    answer: Arc<AnswerPresent>,
    emit: Mutex<Option<srava_prompt_builder::Emit<srava_prompt_builder::Typed>>>,
    /// What the field on the page holds; `None` while it is closed.
    page: Mutex<Option<String>>,
}

/// The type and nothing else: what it reports is a person's words.
impl std::fmt::Debug for TypingField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypingField").finish_non_exhaustive()
    }
}

impl TypingField {
    pub(crate) fn new(answer: Arc<AnswerPresent>) -> Self {
        Self {
            answer,
            emit: Mutex::new(None),
            page: Mutex::new(None),
        }
    }

    /// Reported with the lock released: what it reaches may show this field
    /// again.
    fn report(&self, typed: srava_prompt_builder::Typed) {
        let emit = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(emit) = emit {
            emit(typed);
        }
    }

    /// What the page holds now, set before it is reported, so Prompt
    /// Builder showing it back is known for the echo it is.
    fn holds(&self, text: &str) {
        *self.page.lock().unwrap_or_else(PoisonError::into_inner) = Some(text.to_owned());
    }

    /// A person typed. The whole field, not the newest keystroke.
    pub(crate) fn typed(&self, text: &str) {
        self.holds(text);
        self.report(srava_prompt_builder::Typed::Changed(
            srava_prompt_builder::Text::new(text),
        ));
    }

    /// A person pressed Enter in the field.
    pub(crate) fn sent(&self, text: &str) {
        self.holds(text);
        self.report(srava_prompt_builder::Typed::Sent(
            srava_prompt_builder::Text::new(text),
        ));
    }

    /// A person closed the field without finishing: the field comes down,
    /// and so does the card unless an answer stood under it.
    pub(crate) fn gave_up(&self) {
        self.answer.gave_up_field();
        *self.page.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.report(srava_prompt_builder::Typed::GaveUp);
    }
}

impl srava_prompt_builder::TypingScreen for TypingField {
    fn start(&self, emit: srava_prompt_builder::Emit<srava_prompt_builder::Typed>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
        // A new written gesture: nothing it shows can be an echo of a
        // report from the one before, so no leftover text is mistaken for
        // one (`follow`).
        *self.page.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn show(&self, field: srava_prompt_builder::Field) {
        let step = {
            let mut page = self.page.lock().unwrap_or_else(PoisonError::into_inner);
            let step = follow(page.as_deref(), &field);
            match &step {
                Follow::Nothing => {}
                Follow::Open(text) => *page = Some(text.clone()),
                Follow::Close => *page = None,
            }
            step
        };
        // No lock held: the card may report back from inside a call.
        match step {
            Follow::Nothing => {}
            Follow::Open(text) => self.answer.open_field(&text),
            Follow::Close => self.answer.close_field(),
        }
    }
}

#[cfg(test)]
mod tests {
    use srava_prompt_builder::{Field, Text};

    use super::*;

    /// Prompt Builder shows back every change a person types. That echo is
    /// never sent — rewriting the field would move their cursor — so only
    /// text the page does not already hold opens it, and any other text
    /// shown while it is open is dropped, not written back.
    #[test]
    fn the_field_only_takes_an_echo_that_matches_what_it_holds() {
        let open = |text: &str| Field::Open(Text::new(text));
        assert_eq!(follow(None, &open("")), Follow::Open(String::new()));
        assert_eq!(follow(None, &open("why")), Follow::Open("why".to_owned()));
        assert_eq!(follow(Some("ab"), &open("ab")), Follow::Nothing);
        assert_eq!(follow(Some("ab"), &open("")), Follow::Nothing);
        assert_eq!(follow(Some("ab"), &open("abc")), Follow::Nothing);
        assert_eq!(follow(Some("ab"), &Field::Closed), Follow::Close);
        assert_eq!(follow(None, &Field::Closed), Follow::Nothing);
    }

    /// A late echo of text the page has since moved past must not undo the
    /// newer text and jump the cursor back: only an echo that still matches
    /// what is held is applied.
    #[test]
    fn a_late_echo_of_text_the_page_has_moved_past_does_not_rewrite_it() {
        let open = |text: &str| Field::Open(Text::new(text));
        assert_eq!(follow(Some("abc"), &open("ab")), Follow::Nothing);
    }

    /// What the field is told to hold is a person's words, never in `Debug`.
    #[test]
    fn private_what_the_field_is_told_never_prints_the_typed_text() {
        let open = Follow::Open("PRIVATE".to_owned());
        assert!(!format!("{open:?}").contains("PRIVATE"));
    }
}
