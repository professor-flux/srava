//! The consent cards standing, which one is drawn, and when it may be
//! answered.
//!
//! **The newest card is drawn, and withdrawal is by identity.** Several
//! questions can stand at once and there is one window, so drawing is
//! last-wins while taking one down must not blank the card on screen when it
//! was not the one showing.
//!
//! **srava's own grant card stands in the same stack**. It answers no
//! question the agent asked: a person's answer to it is taken by the host,
//! and reaches neither the core nor the agent.
//!
//! Beside `ConsentAsk`, not merged into it: that holds which questions may be
//! answered, and is what an answer is checked against; this holds what is on
//! screen, grants included, in the order they were drawn.

use std::time::{Duration, Instant};

use agent_client_protocol_schema::rpc::RequestId;

use super::{Card, grants::Grant};

/// How long a freshly drawn card refuses a click or an Escape.
///
/// Longer than a double-click's second press and a key's first repeat,
/// shorter than anyone reads a question in. A behaviour rather than a
/// geometry, so it is not a token.
pub const ARMING: Duration = Duration::from_millis(400);

/// Which send of a card this is.
///
/// The host attaches one to every card it draws, the page echoes it back
/// with `drawn` and with whatever it posts for a click, and the host checks
/// a click against the report for that exact number — never against
/// whichever card happens to be reported drawn, or whichever is now shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Draw(u64);

impl Draw {
    /// The number as it crosses to the page and back.
    pub const fn number(self) -> u64 {
        self.0
    }
}

impl From<u64> for Draw {
    fn from(number: u64) -> Self {
        Self(number)
    }
}

impl From<Draw> for u64 {
    fn from(draw: Draw) -> Self {
        draw.0
    }
}

/// Whether a click or Escape naming `claimed` may be honoured at `now`: only
/// when it names the card now shown, and the page reported *that* exact send
/// drawn at least `ARMING` ago.
///
/// A card whose send was never reported refuses the click, exactly as one
/// too soon does — a click naming the card before it, or naming this one
/// before its own report arrived, is answered against nothing rather than
/// against another card's time.
pub fn armed(shown: Draw, claimed: Draw, reported: Option<(Draw, Instant)>, now: Instant) -> bool {
    claimed == shown
        && reported.is_some_and(|(draw, at)| {
            draw == claimed && now.saturating_duration_since(at) >= ARMING
        })
}

/// One card waiting to be answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Standing {
    Question {
        id: RequestId,
        card: Card,
    },
    /// A grant srava is missing, asked on its own behalf.
    Grant(Grant),
}

/// What the screen does after the stack changed.
#[derive(Debug, PartialEq)]
pub enum Redraw {
    /// Draw this card, now on top, as this send.
    Draw(Standing, Draw),
    /// Nothing stands: take the card down.
    Leave,
    /// The card on screen is still the one on top.
    Nothing,
}

/// The cards standing, oldest first; the last is the one drawn.
///
/// Pure, so the stack's rules are tests on any host. A question is up
/// exactly while the stack is non-empty: every change returns the `Redraw`
/// that keeps the screen, and with it `question_up`, in step. Every draw —
/// even a redraw of a card already sent, such as the one after a refused
/// press — gets its own, unrepeated `Draw` number.
#[derive(Debug, Default)]
pub struct Stack {
    cards: Vec<Standing>,
    sends: u64,
}

impl Stack {
    /// A question arrives, and is drawn over whatever stood.
    pub fn ask(&mut self, id: RequestId, card: Card) -> Redraw {
        self.cards.push(Standing::Question { id, card });
        self.top()
    }

    /// A grant is missing. Once per grant: a second refused capture while
    /// its card stands is the same thing to say.
    pub fn missing(&mut self, grant: Grant) -> Redraw {
        if self.position_of(grant).is_some() {
            return Redraw::Nothing;
        }
        self.cards.push(Standing::Grant(grant));
        self.top()
    }

    /// The question `id` is withdrawn. The screen changes only if it was
    /// the one showing.
    pub fn withdraw(&mut self, id: &RequestId) -> Redraw {
        let was_showing = matches!(
            self.cards.last(),
            Some(Standing::Question { id: shown, .. }) if shown == id
        );
        self.cards
            .retain(|card| !matches!(card, Standing::Question { id: held, .. } if held == id));
        if was_showing {
            self.top()
        } else {
            Redraw::Nothing
        }
    }

    /// The card for `grant` was answered, and is taken down by identity.
    /// `None` when it no longer stands: it has already been answered.
    pub fn granted(&mut self, grant: Grant) -> Option<Redraw> {
        let index = self.position_of(grant)?;
        self.cards.remove(index);
        // It was not the one showing: leave the screen alone.
        Some(if index == self.cards.len() {
            self.top()
        } else {
            Redraw::Nothing
        })
    }

    /// What is on top now, drawn as a fresh send, or `Leave` when nothing is.
    pub fn top(&mut self) -> Redraw {
        let Some(standing) = self.cards.last().cloned() else {
            return Redraw::Leave;
        };
        self.sends += 1;
        Redraw::Draw(standing, Draw(self.sends))
    }

    fn position_of(&self, grant: Grant) -> Option<usize> {
        self.cards
            .iter()
            .position(|card| matches!(card, Standing::Grant(held) if *held == grant))
    }

    /// Whether a card stands, and so whether a question is up.
    pub fn question_up(&self) -> bool {
        !self.cards.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: i64) -> RequestId {
        RequestId::Number(n)
    }

    /// Any card will do as a question's: the stack never reads it.
    fn card() -> Card {
        super::super::grants::grant_card(Grant::Capture)
    }

    fn question(n: i64) -> Standing {
        Standing::Question {
            id: id(n),
            card: card(),
        }
    }

    /// Whether `redraw` draws `standing`, whatever its send number.
    fn draws(redraw: &Redraw, standing: &Standing) -> bool {
        matches!(redraw, Redraw::Draw(drawn, _) if drawn == standing)
    }

    #[test]
    fn withdrawing_a_question_that_is_not_on_top_does_not_redraw() {
        let mut stack = Stack::default();
        let _ = stack.ask(id(1), card());
        let _ = stack.ask(id(2), card());
        assert!(stack.withdraw(&id(1)) == Redraw::Nothing);
        assert!(stack.question_up());
    }

    #[test]
    fn withdrawing_the_top_draws_the_next_and_the_last_leaves() {
        let mut stack = Stack::default();
        let _ = stack.ask(id(1), card());
        let _ = stack.ask(id(2), card());
        assert!(draws(&stack.withdraw(&id(2)), &question(1)));
        assert!(stack.withdraw(&id(1)) == Redraw::Leave);
        assert!(!stack.question_up());
    }

    #[test]
    fn a_grant_is_taken_down_by_identity_when_it_is_not_on_top() {
        let mut stack = Stack::default();
        let _ = stack.missing(Grant::Capture);
        let _ = stack.ask(id(1), card());
        assert!(stack.granted(Grant::Capture) == Some(Redraw::Nothing));
        // The question is all that stands.
        assert!(stack.withdraw(&id(1)) == Redraw::Leave);
    }

    #[test]
    fn a_grant_on_top_draws_what_is_beneath_it() {
        let mut stack = Stack::default();
        let _ = stack.ask(id(1), card());
        let _ = stack.missing(Grant::Chord);
        let redraw = stack.granted(Grant::Chord);
        assert!(redraw.is_some_and(|r| draws(&r, &question(1))));
    }

    #[test]
    fn granting_a_grant_no_longer_standing_does_nothing() {
        let mut stack = Stack::default();
        let _ = stack.ask(id(1), card());
        assert!(stack.granted(Grant::Capture).is_none());
        let _ = stack.missing(Grant::Capture);
        assert!(stack.granted(Grant::Capture).is_some());
        assert!(stack.granted(Grant::Capture).is_none());
        assert!(stack.question_up(), "the question still stands");
    }

    #[test]
    fn a_duplicate_grant_is_refused() {
        let mut stack = Stack::default();
        assert!(draws(
            &stack.missing(Grant::Capture),
            &Standing::Grant(Grant::Capture)
        ));
        let _ = stack.ask(id(1), card());
        assert!(stack.missing(Grant::Capture) == Redraw::Nothing);
        // One card for it: answering it once takes it away.
        assert!(stack.granted(Grant::Capture).is_some());
        assert!(stack.granted(Grant::Capture).is_none());
    }

    /// A card refuses a click or Escape until it has been up for `ARMING`;
    /// one whose exact send was never reported stays refused — never
    /// approved against some other card's, or some other send's, report.
    #[test]
    fn armed_a_card_is_answerable_only_once_it_can_have_been_seen() {
        let drawn = Instant::now();
        let after = |ms| drawn + Duration::from_millis(ms);
        let one = Draw::from(1);
        let two = Draw::from(2);

        // Drawn long enough ago: accepted.
        assert!(armed(one, one, Some((one, drawn)), after(400)));
        assert!(armed(one, one, Some((one, drawn)), after(5000)));
        // Not yet: exactly as it was drawn, a double-click's second press,
        // and the boundary just short of ARMING.
        assert!(
            !armed(one, one, Some((one, drawn)), drawn),
            "answered as it was drawn"
        );
        assert!(
            !armed(one, one, Some((one, drawn)), after(80)),
            "a double-click's second press"
        );
        assert!(!armed(one, one, Some((one, drawn)), after(399)));

        // A card never reported drawn cannot be answered, however long it
        // has stood.
        assert!(
            !armed(one, one, None, after(5000)),
            "a card nobody reported drawing can never be answered"
        );

        // B replacing A: a click naming B before B's own draw was reported
        // is refused, even though A was reported armed long ago — never
        // approved against the card before it.
        assert!(
            !armed(two, two, Some((one, drawn)), after(5000)),
            "answered against the card before it"
        );

        // A click naming an older card, even one that was itself reported
        // drawn and armed, is refused once it is no longer the one shown.
        assert!(
            !armed(two, one, Some((one, drawn)), after(5000)),
            "an older card's number, still armed, is not the one showing"
        );

        // A report stamped before its own draw counts nothing early.
        assert!(
            !armed(one, one, Some((one, after(10))), drawn),
            "a press stamped before the draw counted"
        );
    }

    /// `question_up`, as the screen keeps it — set by a draw, cleared by a
    /// leave, untouched by nothing — is exactly "the stack is non-empty",
    /// through every kind of change.
    #[test]
    fn the_stack_is_empty_exactly_when_no_question_is_up() {
        let steps: [fn(&mut Stack) -> Redraw; 10] = [
            |s| s.ask(id(1), card()),
            |s| s.missing(Grant::Capture),
            |s| s.missing(Grant::Capture),
            |s| s.ask(id(2), card()),
            |s| s.withdraw(&id(1)),
            |s| s.granted(Grant::Capture).unwrap_or(Redraw::Nothing),
            |s| s.withdraw(&id(7)),
            |s| s.withdraw(&id(2)),
            |s| s.missing(Grant::Chord),
            |s| s.granted(Grant::Chord).unwrap_or(Redraw::Nothing),
        ];
        let mut stack = Stack::default();
        let mut up = false;
        for (n, step) in steps.iter().enumerate() {
            match step(&mut stack) {
                Redraw::Draw(..) => up = true,
                Redraw::Leave => up = false,
                Redraw::Nothing => {}
            }
            assert_eq!(up, stack.question_up(), "after step {n}");
        }
        assert!(!up, "every card was answered");
    }
}
