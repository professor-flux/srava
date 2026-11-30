//! `screens::answer`, against a real window.
//!
//! A renderer and nothing more: `screen::reduce` decides what is on the
//! card, `screens::answer` decides what heads it, whether it rises, which card
//! holds the keyboard and what a way out does, and the core decides what any
//! of it means. What lives here is the window,
//! the field a written gesture opens in it, and the three ways a person
//! takes it down.

pub(crate) mod contract;
pub(crate) mod typing;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) use crate::screens::answer::Closing;
use crate::screens::answer::Told;
use crate::screens::answer::screen::{Screen, reduce};
use crate::screens::answer::{
    self as rule, AfterField, Answering, Raise, after_field, closing, giving_up_leaves,
    keeps_off_the_screen, sends_screen,
};

use self::contract::{AnswerScreen, AnswerTold};
use self::typing::TypingField;
use crate::bridge::page::Page;
use crate::screens::keyboard::{Cards, Keyboard, arrival, keyboard, lost_to_srava, returned};
use crate::window::presence::{Move, Presence};
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// What the answer window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Answer.label(),
    page: "answer.html",
    title: "srava — answer",
};

/// The answer card's width: as wide as the sessions panel's rail and list
/// (`sessions::PANEL_WIDTH`), so what hangs from the notch is one width. Narrower than the consent
/// card's 420: this one is prose to be read down rather than a command to
/// be checked across. Generated into the page as `--answer-width`.
pub(crate) const ANSWER_WIDTH: f64 = 56.0 + 260.0;

/// The answer card stops growing here and its body scrolls: its pane at the
/// design's 400, under the panel's top bar (the 32 of the mark, and the
/// 8 below it) inside the panel's 8 all round. A long answer is never
/// shortened — it is made reachable — but a card that grew with it would
/// become a window covering the thing it describes. `--answer-max-h`.
pub(crate) const ANSWER_MAX_HEIGHT: f64 = 8.0 + 32.0 + 8.0 + 400.0 + 8.0;

/// How often the pointer is read against the card. The card's window holds
/// its shadow's room around the panel, and the pointer over that room is
/// over the window still, so no event says it left the panel; it is read
/// instead, as the sessions panel reads it.
const POINTER_POLL: std::time::Duration = std::time::Duration::from_millis(50);

/// Takes the pointer over the card and lets it through its shadow's room,
/// for the life of the process. Off macOS no thread is started: Linux lets
/// the shadow's room through by the window's input region instead, set as
/// the card is measured (`Surface::take_pointer_only_within`).
pub(crate) fn watch_the_pointer(window: Arc<Surface>) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let watching = std::thread::Builder::new()
        .name("srava-answer-pointer".into())
        .spawn(move || {
            loop {
                std::thread::sleep(POINTER_POLL);
                window.take_pointer_over(ANSWER_WIDTH);
            }
        });
    if let Err(e) = watching {
        tracing::warn!(
            error = %e,
            "the answer card's pointer is not watched; its shadow takes a click"
        );
    }
}

/// Everything the card shows, and which draw it is: locked together so a
/// screen and its number are read and written as one (`AnswerPresent::draw`),
/// and a redraw from two racing threads can never number itself behind one
/// already sent.
struct Drawing {
    screen: Screen,
    /// Which draw this is, counted from 1 per run (`AnswerScreen::drawn`).
    drawn: u64,
}

/// The type only: `Drawing` holds the agent's text in `screen`.
impl fmt::Debug for Drawing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Drawing")
    }
}

impl Drawing {
    /// The next screen to send, numbered and folded with the field's state
    /// as one step: `None` while the person's own field is open (the screen
    /// stays folded, unsent, and unnumbered — `sends_screen`); otherwise the
    /// counter advances and the screen carries it.
    fn next(
        &mut self,
        field_open: bool,
        heading: Option<&str>,
        reply: Option<crate::screens::answer::ReplyId>,
    ) -> Option<AnswerScreen> {
        if !sends_screen(field_open) {
            return None;
        }
        self.drawn += 1;
        Some(AnswerScreen::of(heading, reply, &self.screen, self.drawn))
    }
}

/// Draws the answer card.
pub(crate) struct AnswerPresent {
    surface: Arc<Surface>,
    /// The card's page, told only what the answer card can be told.
    page: Page<AnswerTold>,
    /// Everything the card shows, folded from everything it was told.
    /// Holds the agent's own text, so it never reaches a log or a `Debug`.
    screen: Mutex<Drawing>,
    answering: Mutex<Answering>,
    presence: Mutex<Presence>,
    /// The consent card's window, brought in front of this one when an
    /// answer arrives under a standing question.
    question: Arc<Surface>,
    /// The sessions panel's window: it keeps the keyboard over this one
    /// arriving, or over a field on it closing, while it is up.
    panel: Arc<Surface>,
    /// What the consent card and this one share (`crate::screens::keyboard::Cards`): whether a question
    /// holds the keyboard, and whether the field is open.
    cards: Arc<Cards>,
    /// Whether an answer stands under the open field, to come back when it
    /// closes: the card was up when the field opened, or an answer rose
    /// while it was open.
    under_field: AtomicBool,
}

/// The type and nothing else: the screen holds the agent's text.
impl fmt::Debug for AnswerPresent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnswerPresent").finish_non_exhaustive()
    }
}

impl AnswerPresent {
    pub(crate) fn new(
        surface: Arc<Surface>,
        question: Arc<Surface>,
        panel: Arc<Surface>,
        cards: Arc<Cards>,
    ) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            screen: Mutex::new(Drawing {
                screen: Screen::default(),
                drawn: 0,
            }),
            answering: Mutex::new(Answering::default()),
            presence: Mutex::new(Presence::default()),
            question,
            panel,
            cards,
            under_field: AtomicBool::new(false),
        }
    }

    /// Sends the latest of each kind again, for a page that has just loaded.
    pub(crate) fn resend(&self) {
        self.page.resend();
    }

    /// What a way out of the card does now.
    pub(crate) fn closing(&self) -> Closing {
        closing(self.cards.field_open())
    }

    /// A person clicked in another application: the primary way a click
    /// outside is seen, by the global monitor `on_clicks_elsewhere` installs.
    /// `None` unless the card has appeared — a card still waiting on its
    /// measurement was never seen, so a click elsewhere is not a click
    /// outside it.
    pub(crate) fn clicked_elsewhere(&self) -> Option<Closing> {
        let up = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_up();
        up.then(|| self.closing())
    }

    /// The card lost the keyboard. A click outside, unless it went to one of
    /// srava's own windows — a question, or the sessions panel — arriving is
    /// not the person being done with the answer.
    pub(crate) fn lost_keyboard(&self) -> Option<Closing> {
        (!lost_to_srava(self.cards.question_up(), self.cards.panel_up())).then(|| self.closing())
    }

    /// The card took the keyboard. Under a standing question that is a click
    /// on the answer, and the question keeps both its place in front and the
    /// keyboard — unless the person's own field is open, which keeps it
    /// (`screens::keyboard::keyboard`).
    pub(crate) fn took_keyboard(&self) {
        let holder = keyboard(self.cards.question_up(), self.cards.field_open());
        if holder == Keyboard::Question {
            self.question.bring_forward();
            self.question.return_keyboard();
        }
    }

    /// The page measured the card it drew.
    pub(crate) fn measured(&self, width: f64, height: f64) {
        // What the page drew, and the room its shadow is drawn in.
        let Some(size) =
            crate::window::size::card_size(width, height, ANSWER_WIDTH, ANSWER_MAX_HEIGHT)
                .map(crate::window::size::with_shadow)
        else {
            return;
        };
        self.surface.take_pointer_only_within(size, ANSWER_WIDTH);
        let step = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .measured();
        match step {
            Move::Appear => {
                let arrival = arrival(
                    self.cards.question_up(),
                    self.cards.field_open(),
                    self.cards.panel_up(),
                );
                self.surface.drop_card(size, arrival.keyboard);
                if !arrival.above_question {
                    self.question.bring_forward();
                }
            }
            Move::Resize => self.surface.resize_card(size),
            Move::Nothing | Move::Leave => {}
        }
    }

    /// A person closed the card: its close button, Escape, or a click
    /// anywhere else.
    ///
    /// Nothing is reported. A dismissal says the person is done looking at
    /// this answer for now: a streaming chunk does not bring it back, but
    /// the reply's own end does, showing everything that arrived while it
    /// was closed (`Answering::dismissed`, `shown`'s `TurnFinished` arm). A
    /// card already down — including one that lost the keyboard because it
    /// was just taken down — is left alone.
    pub(crate) fn dismissed(&self) {
        let showing = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_showing();
        if !showing {
            return;
        }
        self.answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .dismissed();
        self.leave();
    }

    /// A written gesture opened: put the field up holding `text`, and the
    /// card with it.
    ///
    /// The field takes the keyboard, a standing question's included, and
    /// the question keeps its place in front (`keyboard`). A card
    /// already up takes it here; one still arriving, when it appears.
    pub(crate) fn open_field(&self, text: &str) {
        let was_up = {
            let mut presence = self.presence.lock().unwrap_or_else(PoisonError::into_inner);
            let was_up = presence.is_showing();
            presence.drawn();
            was_up
        };
        self.under_field.store(was_up, Ordering::SeqCst);
        {
            let _screen = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
            self.cards.open_field();
            self.page.send(AnswerTold::OpenField(text.to_owned()));
        }
        self.surface.return_keyboard();
    }

    /// The field comes down. The card comes back for the answer that stood
    /// under it, and goes if there was none (`back_after_field`). Nothing,
    /// for a gesture that never opened one.
    pub(crate) fn close_field(&self) {
        let _ = self.closed_field();
    }

    /// The person gave up on the field. The field comes down as it does at
    /// `close_field`, and the card with it — unless an answer the person had
    /// not closed stood under it and came back (`giving_up_leaves`).
    pub(crate) fn gave_up_field(&self) {
        if giving_up_leaves(self.closed_field()) {
            self.leave();
        }
    }

    fn closed_field(&self) -> AfterField {
        let after = {
            let drawing = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
            let was_open = self.cards.close_field();
            let blank = drawing.screen.blank();
            let after = after_field(was_open, self.under_field.load(Ordering::SeqCst), blank);
            if after != AfterField::Nothing {
                self.page.send(AnswerTold::CloseField);
            }
            after
        };
        if after == AfterField::Nothing {
            return after;
        }
        if after == AfterField::Back {
            self.draw();
        } else {
            self.leave();
        }
        // The field held the keyboard; with it closed, it goes to the
        // sessions panel while that is up, next to a standing question, and
        // otherwise to whichever card `screens::keyboard` names.
        match returned(self.cards.panel_up(), self.cards.question_up(), false) {
            Keyboard::Panel => self.panel.return_keyboard(),
            Keyboard::Question => {
                self.question.bring_forward();
                self.question.return_keyboard();
            }
            Keyboard::Answer => {}
        }
        after
    }

    /// Takes the card down, if it is up.
    pub(crate) fn leave(&self) {
        let step = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .left();
        if step == Move::Leave {
            self.surface.lift();
        }
    }

    fn draw(&self) {
        let mut drawing = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
        let (heading, reply) = {
            let answering = self
                .answering
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (answering.heading().map(str::to_owned), answering.reply())
        };
        let Some(message) = drawing.next(self.cards.field_open(), heading.as_deref(), reply) else {
            return;
        };
        self.presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drawn();
        self.page.send(AnswerTold::Screen(message));
    }
}

impl rule::Present for AnswerPresent {
    fn show(&self, shown: &Told) {
        // Session bookkeeping is shown to this surface's log, by length and
        // never by text, and kept off the card — ahead of `reduce`, because
        // `reduce` would write it onto the face (see `keeps_off_the_screen`).
        if let Some(text) = keeps_off_the_screen(shown) {
            tracing::debug!(
                bytes = text.len(),
                "the agent's session bookkeeping, kept off the screen"
            );
            return;
        }

        let raise = self
            .answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .shown(shown);

        // Folded in whatever the card is doing: a chunk dropped here is one
        // `TurnFinished` can never recover.
        reduce(
            &mut self
                .screen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .screen,
            shown,
        );

        match raise {
            Raise::Up => {
                // Drawn behind an open field, and shown once it closes.
                self.under_field.store(true, Ordering::SeqCst);
                self.draw();
            }
            Raise::IfUp => {
                let showing = self
                    .presence
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_showing();
                if showing {
                    self.draw();
                }
            }
            Raise::Quiet => {}
        }
    }

    fn heard(&self, words: Option<&str>) {
        self.answering
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .heard(words);
    }
}

/// Whether the answer card closes when it loses focus. Not on Linux: Hyprland
/// reports no click in another application, only that focus moved, and with
/// focus following the pointer a move of the mouse moves it — confirmed
/// live: the card closed whenever the pointer left it. A click can't be
/// told from a move there, so neither closes the card.
const CLOSES_ON_FOCUS_LOSS: bool = !cfg!(target_os = "linux");

/// The answer card's third way out, a click outside it, seen twice.
///
/// First, any click in another application, seen by a global monitor
/// (`on_clicks_elsewhere`) — the one that works whether or not the card ever
/// held the keyboard. Second, the card losing the keyboard, unless a
/// question or the sessions panel took it (`AnswerPresent::lost_keyboard`).
/// Both are installed once and do nothing while the card is down.
///
/// Not on Linux ([`CLOSES_ON_FOCUS_LOSS`]): there the card closes by its
/// own button, Escape, or the next answer.
pub(crate) fn watch_clicks_outside(
    window: &Surface,
    answer: &Arc<AnswerPresent>,
    typing: &Arc<TypingField>,
) {
    if CLOSES_ON_FOCUS_LOSS {
        let answer = Arc::clone(answer);
        let typing = Arc::clone(typing);
        window.on_clicks_elsewhere(move || {
            close_answer(&answer, &typing, answer.clicked_elsewhere());
        });
    }
    let answer = Arc::clone(answer);
    let typing = Arc::clone(typing);
    window.window().on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(false) if CLOSES_ON_FOCUS_LOSS => {
            close_answer(&answer, &typing, answer.lost_keyboard());
        }
        // Under a question, a click on the answer hands the keyboard and the
        // front straight back to the question.
        tauri::WindowEvent::Focused(true) => answer.took_keyboard(),
        _ => {}
    });
}

/// Takes the answer card down the way `closing` says: giving up on an open
/// field's utterance, as Escape in it does, or dismissing the answer.
pub(crate) fn close_answer(answer: &AnswerPresent, typing: &TypingField, closing: Option<Closing>) {
    match closing {
        Some(Closing::GiveUp) => typing.gave_up(),
        Some(Closing::Dismiss) => answer.dismissed(),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A redraw is held, not sent, while the field is open: the screen stays
    /// folded and the counter does not advance.
    #[test]
    fn a_field_open_holds_the_screen_without_numbering_it() {
        let mut drawing = Drawing {
            screen: Screen::default(),
            drawn: 5,
        };
        assert!(drawing.next(true, None, None).is_none());
        assert_eq!(
            drawing.drawn, 5,
            "the counter must not advance while nothing is sent"
        );
    }

    /// A closed field draws and numbers the screen as one step: the heading
    /// and the drawn count come from the same call.
    #[test]
    fn a_closed_field_draws_and_numbers_the_screen() {
        let mut drawing = Drawing {
            screen: Screen::default(),
            drawn: 5,
        };
        let message = drawing
            .next(false, Some("a question"), None)
            .expect("drawn");
        assert_eq!(drawing.drawn, 6);
        let json = serde_json::to_value(message).expect("serialisable");
        assert_eq!(json["drawn"], 6);
        assert_eq!(json["heading"], "a question");
    }
}
