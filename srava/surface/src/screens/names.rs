//! What a person calls a session: the words of the latest prompt they asked
//! in it, as the answer card heads its reply with them. A session's id is
//! the agent's, not a name a person saw anywhere, so a question is put to
//! them under these words (`turn-view/docs/design.md` §1: a question is
//! shown with the session that asks it).

use core::fmt;
use std::sync::{Mutex, PoisonError};

use srava_turn_view::{ContentBlock, SessionId, Turn};

/// Each session's name, learnt from the turns Turn View shows.
#[derive(Default)]
pub struct SessionNames {
    names: Mutex<Vec<(SessionId, String)>>,
}

/// How many are known, never the words.
impl fmt::Debug for SessionNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known = self
            .names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        f.debug_struct("SessionNames")
            .field("known", &known)
            .finish()
    }
}

impl SessionNames {
    /// Learns each session's name from its latest turn.
    pub fn learn(&self, turns: &[Turn]) {
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        for turn in turns {
            // A prompt no session took names no session.
            let Some(session) = &turn.session else {
                continue;
            };
            let Some(words) = asked_words(turn) else {
                continue;
            };
            match names.iter_mut().find(|(known, _)| known == session) {
                Some((_, name)) => *name = words,
                None => names.push((session.clone(), words)),
            }
        }
    }

    /// What a person calls `session`: the words its latest prompt asked,
    /// else its id, which is all there is.
    pub fn name(&self, session: &SessionId) -> String {
        self.names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(known, _)| known == session)
            .map_or_else(|| session.to_string(), |(_, name)| name.clone())
    }
}

/// The words a turn asked, as its first text block.
fn asked_words(turn: &Turn) -> Option<String> {
    turn.asked.iter().find_map(|block| match block {
        ContentBlock::Text(text) if !text.text.trim().is_empty() => Some(text.text.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use srava_turn_view::{Log, TurnState};

    use super::*;

    fn turn(session: &str, asked: &str) -> Turn {
        Turn {
            id: srava_turn_view::TurnId(0),
            session: Some(SessionId::new(session)),
            asked: Arc::from(vec![ContentBlock::from(asked)]),
            said: Log::default(),
            state: TurnState::Running,
        }
    }

    /// Two sessions ask; each is named by what the person asked in it, and
    /// a later prompt in a session renames it.
    #[test]
    fn consent_a_session_is_named_by_the_words_its_latest_prompt_asked() {
        let names = SessionNames::default();
        names.learn(&[turn("s1", "fix the build"), turn("s2", "why is it slow")]);
        assert_eq!(names.name(&SessionId::new("s2")), "why is it slow");
        assert_eq!(names.name(&SessionId::new("s1")), "fix the build");
        names.learn(&[turn("s1", "and the tests"), turn("s2", "why is it slow")]);
        assert_eq!(names.name(&SessionId::new("s1")), "and the tests");
    }

    /// A session no turn was seen for is named by its id, never by nothing.
    #[test]
    fn a_session_with_no_words_is_named_by_its_id() {
        let names = SessionNames::default();
        names.learn(&[turn("s1", "   ")]);
        assert_eq!(names.name(&SessionId::new("s1")), "s1");
        assert_eq!(names.name(&SessionId::new("s3")), "s3");
    }

    #[test]
    fn a_turn_in_no_session_names_no_session() {
        let names = SessionNames::default();
        let mut sessionless = turn("s1", "never sent");
        sessionless.session = None;
        names.learn(&[sessionless]);
        assert_eq!(names.name(&SessionId::new("s1")), "s1");
    }
}
