//! Which of three windows takes the keyboard (`surface/docs/design.md` §2,
//! The keyboard goes to the person's own field):
//! the one thing Surface decides between the answer card, the consent card
//! and the sessions panel. When the typing field and a question are both
//! up, the field takes the keyboard.
//!
//! `Cards` is the only state the three windows share, held in one value
//! instead of three loose flags; `keyboard` and `arrival` are the rule,
//! pure, so it is a test on any host.

use std::sync::atomic::{AtomicBool, Ordering};

/// The state the three windows share.
#[derive(Debug, Default)]
pub(crate) struct Cards {
    /// Whether a card holds the keyboard: the consent card sets it, the card
    /// beneath reads it.
    question_up: AtomicBool,
    /// Whether the person's own field is open: the answer card sets it, and
    /// it outranks a question for the keyboard.
    field_open: AtomicBool,
    /// Whether the sessions panel is up: it holds the keyboard while it is.
    panel_up: AtomicBool,
}

impl Cards {
    pub(crate) fn question_up(&self) -> bool {
        self.question_up.load(Ordering::SeqCst)
    }

    pub(crate) fn set_question_up(&self, up: bool) {
        self.question_up.store(up, Ordering::SeqCst);
    }

    pub(crate) fn field_open(&self) -> bool {
        self.field_open.load(Ordering::SeqCst)
    }

    pub(crate) fn open_field(&self) {
        self.field_open.store(true, Ordering::SeqCst);
    }

    /// Closes the field, saying whether it was open.
    pub(crate) fn close_field(&self) -> bool {
        self.field_open.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn panel_up(&self) -> bool {
        self.panel_up.load(Ordering::SeqCst)
    }

    pub(crate) fn set_panel_up(&self, up: bool) {
        self.panel_up.store(up, Ordering::SeqCst);
    }
}

/// Which card holds the keyboard, of the answer, a standing question, and
/// the sessions panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keyboard {
    Answer,
    Question,
    Panel,
}

/// A question outranks an answer for the keyboard, and the person's own
/// open field outranks a question.
pub(crate) const fn keyboard(question_up: bool, field_open: bool) -> Keyboard {
    if question_up && !field_open {
        Keyboard::Question
    } else {
        Keyboard::Answer
    }
}

/// How an answer card arrives, given whether a question stands, whether the
/// person's field is open on it, and whether the sessions panel is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Arrival {
    /// Whether it takes the keyboard.
    pub(crate) keyboard: bool,
    /// Whether it may sit in front of the consent card.
    pub(crate) above_question: bool,
}

/// Under a question the answer never covers it. It takes the keyboard only
/// where `returned` would give it to the answer — the person's own field
/// open, or otherwise neither the panel nor a question standing.
pub(crate) const fn arrival(question_up: bool, field_open: bool, panel_up: bool) -> Arrival {
    Arrival {
        keyboard: matches!(
            returned(panel_up, question_up, field_open),
            Keyboard::Answer
        ),
        above_question: !question_up,
    }
}

/// Whether losing the keyboard was to one of srava's own windows — a
/// question, or the sessions panel — rather than a click into some other
/// application. Either way the person's typing is never given up for it.
pub(crate) const fn lost_to_srava(question_up: bool, panel_up: bool) -> bool {
    question_up || panel_up
}

/// Which card takes the keyboard back when the sessions panel or a question
/// goes: the person's open field first, then the panel while it still
/// stands, or otherwise the card `keyboard` names.
pub(crate) const fn returned(panel_up: bool, question_up: bool, field_open: bool) -> Keyboard {
    if panel_up && !field_open {
        Keyboard::Panel
    } else {
        keyboard(question_up, field_open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A question outranks an answer for the keyboard, and the person's own
    /// open field outranks a question.
    #[test]
    fn keyboard_the_persons_own_field_outranks_a_question_for_the_keyboard() {
        assert_eq!(keyboard(true, false), Keyboard::Question);
        assert_eq!(keyboard(true, true), Keyboard::Answer);
        assert_eq!(keyboard(false, false), Keyboard::Answer);
        assert_eq!(keyboard(false, true), Keyboard::Answer);
    }

    /// An answer arriving under a standing question neither takes the
    /// keyboard from it nor covers it; with no question, it takes both.
    /// With the person's field open it takes the keyboard either way, and
    /// still never covers a question.
    #[test]
    fn keyboard_an_answer_arriving_under_a_question_neither_takes_the_keyboard_nor_covers_it() {
        let cases = [
            // (question_up, field_open) -> (keyboard, above_question)
            ((true, false), (false, false)),
            ((true, true), (true, false)),
            ((false, false), (true, true)),
            ((false, true), (true, true)),
        ];
        for ((question_up, field_open), (keyboard, above_question)) in cases {
            assert_eq!(
                arrival(question_up, field_open, false),
                Arrival {
                    keyboard,
                    above_question
                },
                "question_up {question_up}, field_open {field_open}"
            );
        }
    }

    /// An answer arriving while the sessions panel is up does not take the
    /// keyboard from it either, unless the person's own field is open.
    #[test]
    fn keyboard_an_answer_arriving_while_the_panel_is_up_does_not_take_the_keyboard() {
        assert!(!arrival(false, false, true).keyboard, "the panel keeps it");
        assert!(
            arrival(false, true, true).keyboard,
            "the person's own open field still outranks the panel"
        );
        assert!(
            arrival(false, false, false).keyboard,
            "unaffected: nothing takes it with the panel down and no question up"
        );
    }

    /// The two cards read one value, so what one sets the other sees: a
    /// question drawn is up for the answer card, and closing the field
    /// says whether there was one open to close.
    #[test]
    fn keyboard_what_one_card_sets_the_other_reads() {
        let cards = Cards::default();
        assert!(!cards.question_up());
        assert!(!cards.field_open());

        cards.set_question_up(true);
        cards.open_field();
        assert!(cards.question_up());
        assert!(cards.field_open());

        assert!(cards.close_field(), "it was open");
        assert!(!cards.close_field(), "and is not any more");
        assert!(!cards.field_open());
    }

    /// The field in the conversation beside the sessions list is not the
    /// person's own field (the typing field): nothing but the answer card,
    /// which draws the typing field, opens the field, so a question
    /// arriving while a person writes in the chat takes the keyboard, and
    /// it comes back to the panel when the question goes.
    #[test]
    fn keyboard_a_question_takes_the_keyboard_from_the_chat_field() {
        fn calls(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the source").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    calls(&path, found);
                } else if std::fs::read_to_string(&path)
                    .is_ok_and(|text| text.contains("cards.open_field()"))
                {
                    found.push(path);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        calls(&src, &mut found);
        found.retain(|path| !path.ends_with("screens/keyboard.rs"));
        assert_eq!(
            found,
            [src.join("surfaces/answer/mod.rs")],
            "only the answer card opens the field"
        );

        let cards = Cards::default();
        cards.set_panel_up(true);
        assert_eq!(keyboard(true, cards.field_open()), Keyboard::Question);
        assert_eq!(
            returned(cards.panel_up(), false, cards.field_open()),
            Keyboard::Panel
        );
    }

    /// A card losing the keyboard to another of srava's windows is not a click
    /// outside it: the person's typing is never given up for it.
    #[test]
    fn keyboard_losing_it_to_another_srava_window_gives_nothing_up() {
        assert!(lost_to_srava(true, false), "to a question");
        assert!(lost_to_srava(false, true), "to the sessions panel");
        assert!(!lost_to_srava(false, false), "to another application");
    }

    /// While the sessions panel is up it keeps the keyboard when a question
    /// leaves, unless the person's own field is open, which takes it back;
    /// once the panel is down, the keyboard goes where `keyboard` says.
    #[test]
    fn keyboard_a_question_leaving_returns_the_keyboard_to_the_panel_while_it_is_up() {
        assert_eq!(returned(true, false, false), Keyboard::Panel);
        assert_eq!(returned(true, true, false), Keyboard::Panel);
        assert_eq!(returned(true, false, true), Keyboard::Answer);
        assert_eq!(returned(true, true, true), Keyboard::Answer);
        assert_eq!(returned(false, true, false), Keyboard::Question);
        assert_eq!(returned(false, true, true), Keyboard::Answer);
        assert_eq!(returned(false, false, false), Keyboard::Answer);
    }

    /// The sessions panel's state is shared like the others.
    #[test]
    fn keyboard_the_panel_being_up_is_read_by_every_card() {
        let cards = Cards::default();
        assert!(!cards.panel_up());
        cards.set_panel_up(true);
        assert!(cards.panel_up());
    }
}
