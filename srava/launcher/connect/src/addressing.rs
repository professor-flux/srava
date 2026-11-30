//! Addressing (`launcher/docs/design.md` §2): a gesture's prompt is handed
//! to the session `ChosenSession.watch` last reported, read when it is
//! handed on. With none current, the prompt waits in a single slot and a
//! session is ensured; a later prompt replaces it. When Session Manager
//! reports none can be opened, the waiting prompt is handed to
//! `Turns.unsent` with why. A message written in a conversation names its
//! session, and is handed to that one, whichever is current.
//! Pure: no agent, no window, no lock.

use core::{fmt, mem};

use srava_prompt_builder::To;
use srava_session_manager::SessionId;
use srava_turn_view::ContentBlock;

/// What Launcher holds between Session Manager's reports and the prompts.
/// A prompt can wait only while no session is current.
#[derive(Debug)]
pub enum Addressing {
    Current(SessionId),
    NoneCurrent { waiting: Option<Asked> },
}

impl Default for Addressing {
    fn default() -> Self {
        Self::NoneCurrent { waiting: None }
    }
}

/// A prompt as Prompt Builder built it.
pub struct Asked(pub Vec<ContentBlock>);

/// Its size, never the person's words.
impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Asked({} blocks)", self.0.len())
    }
}

/// What addressing hears: a prompt built and the session it is for, the
/// current session reported, or why no session could be opened.
#[derive(Debug)]
pub enum Input {
    Prompt(To, Asked),
    Reported(Option<SessionId>),
    Unopened(srava_session_manager::Unopened),
}

/// What to do once the step is taken, with no lock held.
#[derive(Debug)]
pub enum Hand {
    Prompt(SessionId, Asked),
    Ensure,
    /// A prompt no session could be opened for, and why.
    Unsent(Asked, srava_turn_view::Unopened),
}

/// One input stepped: the state it leaves, and what to hand on.
pub fn step(state: &mut Addressing, input: Input) -> Option<Hand> {
    match (mem::take(state), input) {
        // A message names the session it was written in, and goes there,
        // leaving the state as it was: the current session moving
        // meanwhile does not send it to another.
        (kept, Input::Prompt(To::Session(session), asked)) => {
            *state = kept;
            Some(Hand::Prompt(session, asked))
        }
        // A prompt with a session current, or the session a waiting prompt
        // was waiting for: handed on to it.
        (Addressing::Current(session), Input::Prompt(To::Current, asked))
        | (
            Addressing::NoneCurrent {
                waiting: Some(asked),
            },
            Input::Reported(Some(session)),
        ) => {
            *state = Addressing::Current(session.clone());
            Some(Hand::Prompt(session, asked))
        }
        // One slot: a later prompt replaces the one waiting.
        (Addressing::NoneCurrent { .. }, Input::Prompt(To::Current, asked)) => {
            *state = Addressing::NoneCurrent {
                waiting: Some(asked),
            };
            Some(Hand::Ensure)
        }
        // No session could be opened: the prompt waiting for one is shown
        // as what it came to, and the next prompt ensures again.
        (
            Addressing::NoneCurrent {
                waiting: Some(asked),
            },
            Input::Unopened(why),
        ) => Some(Hand::Unsent(asked, unopened(why))),
        // Nothing waits, or a session is current: nothing to hand on.
        (kept, Input::Unopened(_)) => {
            *state = kept;
            None
        }
        (_, Input::Reported(Some(session))) => {
            *state = Addressing::Current(session);
            None
        }
        // The session went: nothing waits, and `take` left `NoneCurrent`.
        (Addressing::Current(_), Input::Reported(None)) => None,
        (waiting @ Addressing::NoneCurrent { .. }, Input::Reported(None)) => {
            *state = waiting;
            None
        }
    }
}

/// Session Manager's why, as Turn View's: variant for variant, the
/// refusal's code and message kept, nothing added.
pub fn unopened(why: srava_session_manager::Unopened) -> srava_turn_view::Unopened {
    use srava_session_manager::Unopened as Chosen;
    use srava_turn_view::Unopened as Turns;
    match why {
        Chosen::Refused { code, message } => Turns::Refused { code, message },
        Chosen::Unreadable => Turns::Unreadable,
        Chosen::AgentGone => Turns::AgentGone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> SessionId {
        SessionId::new(id)
    }

    fn asked(words: &str) -> Asked {
        Asked(vec![ContentBlock::from(words)])
    }

    fn to(hand: Option<Hand>) -> Option<(SessionId, Vec<ContentBlock>)> {
        match hand {
            Some(Hand::Prompt(session, asked)) => Some((session, asked.0)),
            _ => None,
        }
    }

    #[test]
    fn addressing_a_prompt_goes_to_the_session_last_reported() {
        let mut state = Addressing::default();
        assert!(step(&mut state, Input::Reported(Some(s("s1")))).is_none());
        assert!(step(&mut state, Input::Reported(Some(s("s2")))).is_none());
        assert_eq!(
            to(step(&mut state, Input::Prompt(To::Current, asked("hi")))),
            Some((s("s2"), vec![ContentBlock::from("hi")]))
        );
    }

    #[test]
    fn addressing_with_none_current_the_prompt_waits_and_a_session_is_ensured() {
        let mut state = Addressing::default();
        assert!(matches!(
            step(&mut state, Input::Prompt(To::Current, asked("hi"))),
            Some(Hand::Ensure)
        ));
        assert!(matches!(
            state,
            Addressing::NoneCurrent { waiting: Some(_) }
        ));
    }

    #[test]
    fn addressing_the_waiting_prompt_goes_to_the_session_reported_next() {
        let mut state = Addressing::default();
        step(&mut state, Input::Prompt(To::Current, asked("hi")));
        assert_eq!(
            to(step(&mut state, Input::Reported(Some(s("s1"))))),
            Some((s("s1"), vec![ContentBlock::from("hi")]))
        );
        assert!(matches!(state, Addressing::Current(ref id) if *id == s("s1")));
    }

    #[test]
    fn addressing_a_later_prompt_replaces_the_one_waiting() {
        let mut state = Addressing::default();
        step(&mut state, Input::Prompt(To::Current, asked("first")));
        assert!(matches!(
            step(&mut state, Input::Prompt(To::Current, asked("second"))),
            Some(Hand::Ensure)
        ));
        assert_eq!(
            to(step(&mut state, Input::Reported(Some(s("s1"))))),
            Some((s("s1"), vec![ContentBlock::from("second")]))
        );
    }

    #[test]
    fn addressing_none_reported_keeps_the_prompt_waiting() {
        let mut state = Addressing::default();
        step(&mut state, Input::Prompt(To::Current, asked("hi")));
        assert!(step(&mut state, Input::Reported(None)).is_none());
        assert!(matches!(
            state,
            Addressing::NoneCurrent { waiting: Some(_) }
        ));
    }

    #[test]
    fn addressing_after_the_session_closes_the_next_prompt_ensures_again() {
        let mut state = Addressing::default();
        step(&mut state, Input::Reported(Some(s("s1"))));
        step(&mut state, Input::Reported(None));
        assert!(matches!(
            step(&mut state, Input::Prompt(To::Current, asked("hi"))),
            Some(Hand::Ensure)
        ));
    }

    /// A message goes to the session it was written in, whichever is
    /// current, and leaves the current session, and a prompt waiting for
    /// one, as they were.
    #[test]
    fn addressing_a_message_goes_to_the_session_it_was_written_in() {
        let mut state = Addressing::default();
        step(&mut state, Input::Reported(Some(s("s1"))));
        let written = |id: &str| Input::Prompt(To::Session(s(id)), asked("and then?"));
        assert_eq!(
            to(step(&mut state, written("s2"))),
            Some((s("s2"), vec![ContentBlock::from("and then?")]))
        );
        assert!(matches!(state, Addressing::Current(ref id) if *id == s("s1")));

        let mut waiting = Addressing::default();
        step(&mut waiting, Input::Prompt(To::Current, asked("hi")));
        assert_eq!(
            to(step(&mut waiting, written("s2"))).map(|(id, _)| id),
            Some(s("s2"))
        );
        assert!(matches!(
            waiting,
            Addressing::NoneCurrent { waiting: Some(_) }
        ));
    }

    #[test]
    fn addressing_a_session_reported_with_nothing_waiting_hands_nothing_on() {
        let mut state = Addressing::default();
        assert!(step(&mut state, Input::Reported(Some(s("s1")))).is_none());
    }

    #[test]
    fn addressing_none_opened_hands_the_waiting_prompt_on_unsent() {
        let mut state = Addressing::default();
        step(&mut state, Input::Prompt(To::Current, asked("hi")));

        let hand = step(
            &mut state,
            Input::Unopened(srava_session_manager::Unopened::AgentGone),
        );

        assert!(matches!(
            hand,
            Some(Hand::Unsent(ref a, srava_turn_view::Unopened::AgentGone))
                if a.0 == vec![ContentBlock::from("hi")]
        ));
        assert!(matches!(state, Addressing::NoneCurrent { waiting: None }));
    }

    #[test]
    fn addressing_a_refusal_is_carried_variant_for_variant() {
        let code = srava_session_manager::ErrorCode::from(-32000);
        assert_eq!(
            unopened(srava_session_manager::Unopened::Refused {
                code,
                message: "no".to_owned()
            }),
            srava_turn_view::Unopened::Refused {
                code,
                message: "no".to_owned()
            }
        );
    }

    #[test]
    fn a_prompts_debug_names_its_size_not_its_words() {
        let debug = format!("{:?}", Hand::Prompt(s("s1"), asked("secret words")));
        assert!(!debug.contains("secret"), "{debug}");
    }
}
