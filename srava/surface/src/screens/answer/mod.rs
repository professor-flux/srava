//! The answer card: what the agent said, under what was asked.
//!
//! This module holds no window. Rendering is behind [`Present`], so every
//! rule here is reachable with no screen present.

use core::fmt;

use crate::screens::answer::event::AgentEvent;

use crate::screens::answer::view::View;

pub mod event;
pub mod markdown;
pub mod screen;
pub mod sound;
pub mod turns;
pub mod view;
pub mod wording;

/// Names one reply on the card: every turn drawn is a reply of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReplyId(u64);

impl ReplyId {
    pub const fn new(n: u64) -> Self {
        Self(n)
    }

    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

/// What the answer card is told, in the order it happened.
#[derive(Clone, PartialEq)]
pub enum Told {
    /// Something the agent sent, for a reply — or for none, which is drawn
    /// under no question.
    FromAgent(Option<ReplyId>, AgentEvent),
    /// A later prompt cancelled the turn: otherwise a cancelled answer and
    /// a slow one look identical from outside.
    Superseded(ReplyId),
    /// A turn stopped being drawn before it finished: what it was still
    /// saying is over, and must not attach itself to the next reply.
    Abandoned(ReplyId),
    /// A turn ended and its reply is complete.
    TurnFinished(ReplyId),
    /// The agent failed or left.
    AgentGone,
}

/// The kind and the reply, never what the agent said.
impl fmt::Debug for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FromAgent(reply, event) => {
                let kind = match event {
                    AgentEvent::Named(_) => "Named",
                    AgentEvent::Unnamed(_) => "Unnamed",
                    AgentEvent::Bookkeeping(_) => "Bookkeeping",
                };
                f.debug_tuple("FromAgent")
                    .field(reply)
                    .field(&kind)
                    .finish()
            }
            Self::Superseded(reply) => f.debug_tuple("Superseded").field(reply).finish(),
            Self::Abandoned(reply) => f.debug_tuple("Abandoned").field(reply).finish(),
            Self::TurnFinished(reply) => f.debug_tuple("TurnFinished").field(reply).finish(),
            Self::AgentGone => f.write_str("AgentGone"),
        }
    }
}

/// What the answer card draws with.
///
/// Returns nothing: showing cannot fail back into the system, so a rendering
/// failure has nowhere to go but a log.
pub trait Present: Send + Sync {
    /// Render something a person will notice. A kind this build cannot name
    /// is still shown: nothing that implements this may match on the
    /// variant and do nothing in a default arm.
    fn show(&self, shown: &Told);

    /// The words heard so far in a gesture, which head the answer that
    /// follows it. `None` when there are none — including when a gesture
    /// ended without sealing and its words went with it.
    fn heard(&self, words: Option<&str>);
}

/// Whether a `Told` should put the answer card up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raise {
    /// Draw it, and bring the card up if it is down.
    Up,
    /// Draw it only if the card is already up.
    IfUp,
    /// Fold it in and draw nothing.
    Quiet,
}

/// What the answer card is headed with, and whether it may rise.
///
/// The screen itself — the reply, the tool lines — is `screen::Screen`'s, and
/// unchanged. This is the two things an answer card adds to it: the question
/// it answers, and a person having closed it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Answering {
    /// The words most recently heard, not yet under any answer. Cleared by
    /// a gesture that ends without sealing (`Present::heard`) and by the
    /// agent leaving, since neither leaves a reply for them to head.
    heard: Option<String>,
    /// The prompt whose reply is on the card; `None` before any.
    prompt: Option<ReplyId>,
    /// The heading fixed when `prompt`'s reply began.
    heading: Option<String>,
    /// Whether a person closed the card for `prompt`'s reply.
    dismissed: bool,
    /// Whether `prompt`'s reply has already reached `TurnFinished`. A card
    /// closed while this is still `false` pops up again at the end that
    /// sets it; once it is `true`, closing the card is final — nothing
    /// left to raise it (`shown`, the `TurnFinished` arm).
    ended: bool,
    /// Whether the latest traffic drawn belongs to no prompt. It masks
    /// `heading` while it holds, but never relabels or erases the reply
    /// underneath: the next chunk attributed back to `prompt` sees the same
    /// heading and the same `dismissed` it left behind.
    unattributed: bool,
}

/// Never the words: they are a person's speech.
impl fmt::Debug for Answering {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answering")
            .field("prompt", &self.prompt)
            .field("heading", &self.heading.is_some())
            .field("dismissed", &self.dismissed)
            .field("unattributed", &self.unattributed)
            .finish_non_exhaustive()
    }
}

impl Answering {
    /// The words heard so far in a gesture.
    pub fn heard(&mut self, words: Option<&str>) {
        self.heard = words.map(str::to_owned);
    }

    /// Something the core showed, and whether the card should rise for it.
    pub fn shown(&mut self, shown: &Told) -> Raise {
        match shown {
            // Traffic credited to no prompt stands under no question.
            // It is drawn — it may raise a card that is not down for a
            // dismissal — but it is not itself a reply, so it never touches
            // `prompt`, `heading`, or `dismissed`: the reply underneath it,
            // if any, is exactly as it was once attributed traffic resumes.
            Told::FromAgent(None, _) => {
                self.unattributed = true;
                Raise::Up
            }
            Told::FromAgent(Some(prompt), _) => {
                if Some(*prompt) != self.prompt {
                    // A new reply. Headed by what was asked, fixed now.
                    self.prompt = Some(*prompt);
                    self.heading = self.heard.take();
                    self.dismissed = false;
                    self.ended = false;
                }
                self.unattributed = false;
                if self.dismissed {
                    Raise::Quiet
                } else {
                    Raise::Up
                }
            }
            // The agent leaving is news whatever was closed. No reply is
            // coming for the words heard, so they head nothing.
            Told::AgentGone => {
                self.dismissed = false;
                self.heard = None;
                Raise::Up
            }
            // A reply that is ready pops a card closed while it was still
            // coming back up, showing everything gathered meanwhile — but
            // only once: a card closed after its reply had already ended
            // has nothing left to raise it.
            Told::TurnFinished(_) => {
                let pops_back = self.dismissed && !self.ended;
                self.ended = true;
                if pops_back {
                    self.dismissed = false;
                    Raise::Up
                } else if self.dismissed {
                    Raise::Quiet
                } else {
                    Raise::IfUp
                }
            }
            // Neither is the reply becoming ready: no window of its own,
            // and a dismissed card stays down through it.
            Told::Superseded(_) | Told::Abandoned(_) => {
                if self.dismissed {
                    Raise::Quiet
                } else {
                    Raise::IfUp
                }
            }
        }
    }

    /// A person closed the card.
    pub fn dismissed(&mut self) {
        self.dismissed = true;
    }

    /// The question the card is headed with, if it has one.
    ///
    /// `None` while the latest traffic drawn belongs to no prompt,
    /// even though a dismissed or attributed reply may still be underneath.
    pub fn heading(&self) -> Option<&str> {
        if self.unattributed {
            None
        } else {
            self.heading.as_deref()
        }
    }

    /// Which prompt's reply is on the card: what tells a reader's place in
    /// one reply from the top of the next, where the face alone cannot — a
    /// finished reply carries no id of its own. `None` before any reply, and
    /// while the latest traffic drawn belongs to no prompt.
    pub fn reply(&self) -> Option<ReplyId> {
        if self.unattributed { None } else { self.prompt }
    }
}

// ── the answer card and its neighbours ──────────────────────────────────
//
// What the answer card's window does is the host's; what a way out means is
// a rule, and lives here where it is a test on any host. Which card holds
// the keyboard is `crate::screens::keyboard`'s.

/// Whether the card comes back for its answer when the field closes.
///
/// Only if an answer was standing under the field. A card the person had
/// closed — dismissed, or given up on — stays closed through a written
/// gesture that follows it, as it does through the rest of its reply.
const fn back_after_field(under_field: bool, blank: bool) -> bool {
    under_field && !blank
}

/// What closing the field did to the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterField {
    /// No field was open.
    Nothing,
    /// The answer under the field came back.
    Back,
    /// There was none, and the card went.
    Gone,
}

pub const fn after_field(was_open: bool, under_field: bool, blank: bool) -> AfterField {
    if !was_open {
        AfterField::Nothing
    } else if back_after_field(under_field, blank) {
        AfterField::Back
    } else {
        AfterField::Gone
    }
}

/// Whether giving up takes the card down: not when the answer under the
/// field came back, which the person had not closed.
pub const fn giving_up_leaves(after: AfterField) -> bool {
    !matches!(after, AfterField::Back)
}

/// Whether the card's screen is sent now: never while the person's own
/// field is open, which the page draws alone; the screen folded meanwhile
/// is sent when the field closes (`after_field`).
pub const fn sends_screen(field_open: bool) -> bool {
    !field_open
}

/// What a way out of the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// A field is open: giving up on the utterance, as Escape in the field
    /// does, so nothing half-typed is left open with no field to finish it.
    GiveUp,
    /// The person is done looking at the answer.
    Dismiss,
}

pub const fn closing(field_open: bool) -> Closing {
    if field_open {
        Closing::GiveUp
    } else {
        Closing::Dismiss
    }
}

/// Session bookkeeping arriving mid-turn, as the text to log instead of
/// drawing — or `None` for anything that must still reach `reduce`. The
/// answer card asks this before it reduces anything.
///
/// Drawing bookkeeping on the card is what "bookkeeping never displaces a reply" forbids: it
/// arrives after a reply is finished (or while one is still streaming) and
/// would take its place, so the thing a person actually asked for is what
/// ends up dropped. `reduce` folds `View::Housekeeping` into `Face::Plain`
/// and *stores* it — not just something `show` could choose not to draw,
/// but a write to the screen that a later draw (the next chunk, the next
/// tool update, `TurnFinished`) would render from. So this has to run ahead
/// of `reduce` and skip the call entirely: returning after calling `reduce`
/// is too late, because by then the face is already overwritten with the
/// bookkeeping text, and every draw after it renders from that until
/// something else happens to overwrite it again.
///
/// `Told::Abandoned` also maps to `View::Housekeeping` (a superseded turn's
/// later, quieter ending), and unlike session bookkeeping it is a turn
/// ending `reduce` must see: it is what clears the tool lines and discards
/// the unparsed buffer. So the check below is on `shown`'s own
/// variant, not on `view_of`'s output — bookkeeping *text* arriving mid-turn
/// (`AgentEvent::Bookkeeping`, and the named updates `view.rs` folds into
/// `Housekeeping`: `SessionInfoUpdate`, `UsageUpdate`,
/// `AvailableCommandsUpdate`, `CurrentModeUpdate`, `ConfigOptionUpdate`) is
/// kept off the screen entirely; a turn *ending* is not, whichever `View` it
/// draws as.
pub fn keeps_off_the_screen(shown: &Told) -> Option<String> {
    if !matches!(shown, Told::FromAgent(..)) {
        return None;
    }
    match view::view_of(shown) {
        View::Housekeeping { text } => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::screens::answer::event::fixtures::named;

    use super::*;

    /// What the agent said reaches no log through what the card is told.
    #[test]
    fn what_the_card_is_told_never_debugs_the_agents_words() {
        let told = Told::FromAgent(Some(ReplyId::new(1)), named());
        let shown = format!("{told:?}");
        assert!(!shown.contains("found"), "{shown}");
    }

    fn two_prompts() -> (ReplyId, ReplyId) {
        (ReplyId::new(1), ReplyId::new(2))
    }

    #[test]
    fn the_heading_is_what_was_heard_before_the_answer_began() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        assert_eq!(
            answering.shown(&Told::FromAgent(Some(first), named())),
            Raise::Up
        );
        assert_eq!(answering.heading(), Some("what is this"));
    }

    #[test]
    fn the_heading_does_not_follow_a_later_gesture_mid_answer() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.heard(Some("and another thing"));
        answering.shown(&Told::FromAgent(Some(first), named()));
        assert_eq!(answering.heading(), Some("what is this"));
    }

    #[test]
    fn a_new_prompts_answer_takes_the_new_words() {
        let (first, second) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.heard(Some("and what is that"));
        answering.shown(&Told::FromAgent(Some(second), named()));
        assert_eq!(answering.heading(), Some("and what is that"));
    }

    /// The card names the reply on it, a new prompt's reply is another, and
    /// traffic credited to no prompt is no prompt's reply.
    #[test]
    fn the_card_names_the_reply_it_shows() {
        let (first, second) = two_prompts();
        let mut answering = Answering::default();
        assert_eq!(answering.reply(), None);
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.shown(&Told::TurnFinished(first));
        assert_eq!(
            answering.reply(),
            Some(first),
            "a finished reply lost its name"
        );
        answering.shown(&Told::FromAgent(None, named()));
        assert_eq!(answering.reply(), None);
        answering.shown(&Told::FromAgent(Some(second), named()));
        assert_eq!(answering.reply(), Some(second));
    }

    #[test]
    fn traffic_credited_to_no_prompt_stands_under_no_question() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        answering.shown(&Told::FromAgent(Some(first), named()));
        assert_eq!(answering.shown(&Told::FromAgent(None, named())), Raise::Up);
        assert_eq!(
            answering.heading(),
            None,
            "traffic belonging to no prompt was presented under a prompt's words"
        );
    }

    #[test]
    fn stray_unattributed_traffic_mid_reply_does_not_lose_the_heading() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.shown(&Told::FromAgent(None, named()));
        answering.shown(&Told::FromAgent(Some(first), named()));
        assert_eq!(answering.heading(), Some("what is this"));
    }

    #[test]
    fn stray_unattributed_traffic_does_not_undismiss_a_closed_answer() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.dismissed();
        answering.shown(&Told::FromAgent(None, named()));
        assert_eq!(
            answering.shown(&Told::FromAgent(Some(first), named())),
            Raise::Quiet
        );
    }

    /// A streaming chunk never raises a dismissed card; only its reply's end
    /// does, showing the whole reply gathered while it was closed.
    #[test]
    fn a_dismissed_answer_is_raised_only_by_the_end_of_its_reply() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.dismissed();
        assert_eq!(
            answering.shown(&Told::FromAgent(Some(first), named())),
            Raise::Quiet,
            "a streaming chunk raised a dismissed answer"
        );
        assert_eq!(
            answering.shown(&Told::TurnFinished(first)),
            Raise::Up,
            "a dismissed answer was not raised when its reply ended"
        );
    }

    /// A card closed once its reply had already ended has nothing left to
    /// raise it: unlike the live end above, a stray repeat of the ending
    /// stays quiet.
    #[test]
    fn a_card_dismissed_after_its_reply_had_already_ended_stays_closed() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.shown(&Told::TurnFinished(first));
        answering.dismissed();
        assert_eq!(
            answering.shown(&Told::TurnFinished(first)),
            Raise::Quiet,
            "a card closed after its reply had already ended was raised again"
        );
    }

    #[test]
    fn a_dismissed_answer_is_raised_by_the_next_prompts_reply() {
        let (first, second) = two_prompts();
        let mut answering = Answering::default();
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.dismissed();
        assert_eq!(
            answering.shown(&Told::FromAgent(Some(second), named())),
            Raise::Up
        );
    }

    #[test]
    fn a_turn_ending_redraws_an_answer_but_never_raises_one() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        assert_eq!(answering.shown(&Told::TurnFinished(first)), Raise::IfUp);
        assert_eq!(answering.shown(&Told::Superseded(first)), Raise::IfUp);
        assert_eq!(answering.shown(&Told::Abandoned(first)), Raise::IfUp);
    }

    /// A gesture that ended without sealing takes its words with it: the
    /// next reply, whose own gesture brought no `Hearing`, is headed by
    /// nothing rather than by the abandoned words.
    #[test]
    fn a_dropped_gestures_words_do_not_head_the_next_reply() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is th"));
        answering.heard(None);
        answering.shown(&Told::FromAgent(Some(first), named()));
        assert_eq!(answering.heading(), None);
    }

    /// A prompt sealed before the agent left gets no reply, so its words
    /// do not wait to head the next one.
    #[test]
    fn the_agent_leaving_takes_the_words_no_reply_will_come_for() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.heard(Some("what is this"));
        answering.shown(&Told::AgentGone);
        answering.shown(&Told::FromAgent(Some(first), named()));
        assert_eq!(answering.heading(), None);
    }

    #[test]
    fn the_agent_leaving_is_always_raised() {
        let (first, _) = two_prompts();
        let mut answering = Answering::default();
        answering.shown(&Told::FromAgent(Some(first), named()));
        answering.dismissed();
        assert_eq!(answering.shown(&Told::AgentGone), Raise::Up);
    }

    /// A card the person closed stays closed through a written gesture that
    /// follows it; one that was up comes back for its answer.
    #[test]
    fn a_closed_answer_stays_closed_through_a_written_gesture() {
        assert!(!back_after_field(false, false), "a closed answer came back");
        assert!(back_after_field(true, false));
        assert!(!back_after_field(true, true), "a blank card came back");
        assert!(!back_after_field(false, true));
    }

    /// A way out with the field open gives the utterance up rather than
    /// leaving it open with no field to finish it.
    #[test]
    fn a_way_out_with_the_field_open_gives_up() {
        assert_eq!(closing(true), Closing::GiveUp);
        assert_eq!(closing(false), Closing::Dismiss);
    }

    /// Closing the field brings back the answer under it, takes a card with
    /// none down, and does nothing when no field was open.
    #[test]
    fn closing_the_field_brings_back_only_an_answer_that_stood_under_it() {
        let cases = [
            // (was_open, under_field, blank) -> after
            ((false, false, false), AfterField::Nothing),
            ((false, true, false), AfterField::Nothing),
            ((false, true, true), AfterField::Nothing),
            ((false, false, true), AfterField::Nothing),
            ((true, true, false), AfterField::Back),
            ((true, true, true), AfterField::Gone),
            ((true, false, false), AfterField::Gone),
            ((true, false, true), AfterField::Gone),
        ];
        for ((was_open, under_field, blank), after) in cases {
            assert_eq!(after_field(was_open, under_field, blank), after);
        }
    }

    /// Giving up does not take down an answer the person had not
    /// closed, which came back when the field closed; it takes the card
    /// down otherwise.
    #[test]
    fn giving_up_leaves_an_answer_the_person_had_not_closed() {
        assert!(!giving_up_leaves(AfterField::Back));
        assert!(giving_up_leaves(AfterField::Gone));
        assert!(giving_up_leaves(AfterField::Nothing));
    }

    /// While the person's field is open, a redraw is folded but not sent; the
    /// field closing brings the answer back (`after_field`).
    #[test]
    fn a_redraw_under_the_open_field_is_held_until_it_closes() {
        assert!(!sends_screen(true));
        assert!(sends_screen(false));
    }
}
