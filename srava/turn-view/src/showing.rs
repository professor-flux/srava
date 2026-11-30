//! Two pure functions: state → the turns shown, state → the questions put
//! to a person.

use std::sync::Arc;

use crate::contract::{Question, Turn, TurnId, TurnState};
use crate::state::State;

/// Every turn in flight, the latest begun and any ended since, the most
/// recently begun last.
pub(crate) fn turns(state: &State) -> Vec<Turn> {
    state
        .sessions
        .iter()
        .map(|entry| entry.slot.turn().clone())
        .collect()
}

/// What a shown turn looks like: its `asked` and `session` are fixed when
/// its id is minted and its `said` only grows, so these three tell every
/// change apart without holding what was said.
#[derive(Debug, PartialEq)]
pub(crate) struct Face {
    id: TurnId,
    said: usize,
    state: TurnState,
}

/// Each shown turn's face, in the order `turns` gives them.
pub(crate) fn faces(state: &State) -> Vec<Face> {
    state
        .sessions
        .iter()
        .map(|entry| {
            let turn = entry.slot.turn();
            Face {
                id: turn.id,
                said: turn.said.len(),
                state: turn.state.clone(),
            }
        })
        .collect()
}

/// Every open question, each with the session that asks it
/// (`turn-view/docs/design.md` §1).
pub(crate) fn questions(state: &State) -> Vec<Question> {
    state
        .questions
        .iter()
        .map(|open| Question {
            id: open.id.clone(),
            session: open.request.session_id.clone(),
            request: Arc::clone(&open.request),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use agent_client_protocol_schema::v1::{
        AgentResponse, ContentChunk, PermissionOption, PermissionOptionKind, PromptResponse,
        RequestPermissionRequest, SessionNotification, SessionUpdate, StopReason, ToolCallUpdate,
        ToolCallUpdateFields,
    };
    use srava_agent_link::{Event, Reply, RequestId};

    use super::*;
    use crate::contract::{Action, ContentBlock, SessionId, TurnState, Unopened};
    use crate::step::{Input, step};

    fn prompt(state: &mut State, session: &str) {
        step(
            state,
            Input::Prompt(
                SessionId::new(session),
                Arc::from(vec![ContentBlock::from("asked")]),
            ),
        );
    }

    fn ask(state: &mut State, id: i64, session: &str) {
        step(
            state,
            Input::Event(Event::Asked(
                RequestId::Number(id),
                Box::new(RequestPermissionRequest::new(
                    SessionId::new(session),
                    ToolCallUpdate::new("tc", ToolCallUpdateFields::new()),
                    vec![
                        PermissionOption::new("a", "Allow", PermissionOptionKind::AllowOnce),
                        PermissionOption::new("r", "Reject", PermissionOptionKind::RejectOnce),
                    ],
                )),
            )),
        );
    }

    #[test]
    fn each_sessions_turn_is_shown_the_latest_begun_last() {
        let mut state = State::default();
        prompt(&mut state, "s1");
        prompt(&mut state, "s2");

        let shown = turns(&state);

        let sessions: Vec<_> = shown.iter().map(|turn| turn.session.clone()).collect();
        assert_eq!(
            sessions,
            vec![Some(SessionId::new("s1")), Some(SessionId::new("s2"))]
        );
        assert_eq!(shown[1].asked.len(), 1);
        assert_eq!(shown[1].state, TurnState::Running);
    }

    #[test]
    fn consent_every_open_question_is_put_but_a_dismissed_one() {
        let mut state = State::default();
        prompt(&mut state, "s1");
        ask(&mut state, 1, "s1");
        ask(&mut state, 2, "s1");
        step(
            &mut state,
            Input::Action(Action::Dismiss(RequestId::Number(1))),
        );

        let ids: Vec<_> = questions(&state)
            .into_iter()
            .map(|question| question.id)
            .collect();

        assert_eq!(ids, vec![RequestId::Number(2)]);
    }

    /// A session prompted again after its turn ended moves to the end: the
    /// order is the order turns began, not the order sessions first appeared.
    #[test]
    fn the_list_is_in_the_order_turns_began_the_latest_last() {
        let mut state = State::default();
        prompt(&mut state, "s1");
        prompt(&mut state, "s2");
        let first = state.sessions[0].slot.turn().id;
        step(
            &mut state,
            Input::Reply(
                first,
                Reply::Answered(Box::new(AgentResponse::PromptResponse(
                    PromptResponse::new(StopReason::EndTurn),
                ))),
            ),
        );
        prompt(&mut state, "s1");

        let sessions: Vec<_> = turns(&state).into_iter().map(|turn| turn.session).collect();
        assert_eq!(sessions.last(), Some(&Some(SessionId::new("s1"))));
        assert_eq!(sessions.first(), Some(&Some(SessionId::new("s2"))));
    }

    /// Two sessions run turns and the second asks: the question names the
    /// second, never the first, so a person never answers for a session
    /// they did not mean.
    #[test]
    fn consent_a_question_names_the_session_that_asks_it() {
        let mut state = State::default();
        prompt(&mut state, "s1");
        prompt(&mut state, "s2");
        ask(&mut state, 1, "s2");

        let put = questions(&state);

        assert_eq!(put.len(), 1);
        assert_eq!(put[0].session, SessionId::new("s2"));
    }

    #[test]
    fn a_turns_face_changes_when_it_says_more_or_moves_on() {
        let mut state = State::default();
        prompt(&mut state, "s1");
        let before = faces(&state);
        step(
            &mut state,
            Input::Event(Event::Updated(Box::new(SessionNotification::new(
                SessionId::new("s1"),
                SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("hi"))),
            )))),
        );
        assert_ne!(faces(&state), before);
        let said = faces(&state);
        step(&mut state, Input::Event(Event::Left));
        assert_ne!(faces(&state), said);
    }

    /// Two prompts no session took, the same reason: the second replaces
    /// the first (`turn-view/docs/design.md` §2, "Addressing"), and a
    /// screen told to show both must be told apart by more than the reason.
    #[test]
    fn a_second_failed_prompt_with_the_same_reason_is_shown() {
        let mut state = State::default();
        step(
            &mut state,
            Input::Unsent(
                Arc::from(vec![ContentBlock::from("one")]),
                Unopened::AgentGone,
            ),
        );
        let first = faces(&state);

        step(
            &mut state,
            Input::Unsent(
                Arc::from(vec![ContentBlock::from("two")]),
                Unopened::AgentGone,
            ),
        );

        assert_ne!(
            faces(&state),
            first,
            "a second failed prompt looked the same as the first"
        );
    }
}
