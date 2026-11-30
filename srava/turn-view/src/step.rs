//! One pure function: state × (`prompt` | `Action` | `Event` | `Reply`) →
//! state × what to send. Every rule of Turn View is here or in `showing`.

use std::fmt;
use std::sync::Arc;

use agent_client_protocol_schema::v1::{
    AgentResponse, CancelNotification, PermissionOptionKind, PromptRequest,
    RequestPermissionOutcome, SelectedPermissionOutcome,
};
use srava_agent_link::{
    Event, Reply, RequestId, RequestPermissionRequest, RequestPermissionResponse,
};

use crate::contract::{
    Action, ContentBlock, Failure, Log, Said, SessionId, Turn, TurnId, TurnState, Unopened,
};
use crate::state::{Open, Session, Slot, State};

/// What happened.
pub(crate) enum Input {
    Prompt(SessionId, Arc<[ContentBlock]>),
    Action(Action),
    Event(Event),
    /// A prompt's reply, bound to its turn when the prompt was sent.
    Reply(TurnId, Reply),
    /// A prompt no session could be opened for, and why.
    Unsent(Arc<[ContentBlock]>, Unopened),
}

/// The kind and whom it concerns, never the prompt: it is a person's words.
impl fmt::Debug for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prompt(session, asked) => f
                .debug_struct("Prompt")
                .field("session", session)
                .field("blocks", &asked.len())
                .finish(),
            Self::Action(action) => f.debug_tuple("Action").field(action).finish(),
            Self::Event(event) => f.debug_tuple("Event").field(event).finish(),
            Self::Reply(turn, reply) => f.debug_tuple("Reply").field(turn).field(reply).finish(),
            Self::Unsent(asked, why) => f
                .debug_struct("Unsent")
                .field("blocks", &asked.len())
                .field("why", why)
                .finish(),
        }
    }
}

/// What to send.
pub(crate) enum Send {
    /// A prompt, and the turn its reply ends.
    Prompt(TurnId, PromptRequest),
    Cancel(CancelNotification),
    Answer(RequestId, RequestPermissionResponse),
}

/// The kind and whom it concerns, never the prompt.
impl fmt::Debug for Send {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prompt(turn, request) => f
                .debug_struct("Prompt")
                .field("turn", turn)
                .field("session", &request.session_id)
                .field("blocks", &request.prompt.len())
                .finish(),
            Self::Cancel(cancel) => f.debug_tuple("Cancel").field(&cancel.session_id).finish(),
            Self::Answer(id, response) => f
                .debug_tuple("Answer")
                .field(id)
                .field(&response.outcome)
                .finish(),
        }
    }
}

pub(crate) fn step(state: &mut State, input: Input) -> Vec<Send> {
    match input {
        Input::Prompt(session, asked) => prompt(state, session, asked),
        Input::Action(Action::Choose(id, option)) => {
            let Some(open) = take(state, &id) else {
                // Answered already, or its turn ended while the click was
                // on its way: the answer it has is its answer.
                return Vec::new();
            };
            if open.offered.contains(&option) {
                vec![Send::Answer(
                    id,
                    RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                        SelectedPermissionOutcome::new(option),
                    )),
                )]
            } else {
                // A choice never offered is not a choice a person made.
                vec![cancelled(id)]
            }
        }
        // Put away without a choice: the undecided answer, from the one
        // place it is made, so a dismissal can never approve.
        Input::Action(Action::Dismiss(id)) => take(state, &id)
            .map(|open| cancelled(open.id))
            .into_iter()
            .collect(),
        Input::Event(event) => heard(state, event),
        Input::Reply(turn, reply) => replied(state, turn, reply),
        Input::Unsent(asked, why) => {
            unsent(state, None, asked, Failure::Unopened(why));
            Vec::new()
        }
    }
}

/// The one answer that is not a person's choice. Every path that answers
/// without one answers this, so none can approve by accident.
fn cancelled(id: RequestId) -> Send {
    Send::Answer(
        id,
        RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled),
    )
}

/// An open question, taken out before it is answered, so a second answer
/// has nothing to answer.
fn take(state: &mut State, id: &RequestId) -> Option<Open> {
    let index = state.questions.iter().position(|open| open.id == *id)?;
    Some(state.questions.remove(index))
}

/// Every question a turn asked, answered `Cancelled`: the turn is over, but
/// the agent is still there to hear the answer.
fn cancel_questions(state: &mut State, turn: TurnId) -> Vec<Send> {
    let (theirs, rest) = std::mem::take(&mut state.questions)
        .into_iter()
        .partition(|open| open.turn == turn);
    state.questions = rest;
    theirs
        .into_iter()
        .map(|open: Open| cancelled(open.id))
        .collect()
}

/// Every question a turn asked, withdrawn with no answer sent: the agent is
/// gone, so nobody is left to receive one (Consent,
/// `turn-view/docs/design.md` §2).
fn drop_questions(state: &mut State, turn: TurnId) {
    state.questions.retain(|open| open.turn != turn);
}

fn prompt(state: &mut State, session: SessionId, asked: Arc<[ContentBlock]>) -> Vec<Send> {
    let Some(index) = state
        .sessions
        .iter()
        .position(|entry| entry.id.as_ref() == Some(&session))
    else {
        return begin(state, session, asked);
    };
    match &mut state.sessions[index].slot {
        Slot::Idle(_) => begin(state, session, asked),
        Slot::Cancelling { waiting, .. } => {
            // One waiting prompt, never a queue: the later one replaces it.
            *waiting = asked;
            Vec::new()
        }
        Slot::Running { .. } => {
            let Slot::Running { mut turn } = std::mem::replace(
                &mut state.sessions[index].slot,
                Slot::Idle(placeholder(Some(&session))),
            ) else {
                return Vec::new();
            };
            let id = turn.id;
            turn.state = TurnState::Superseded;
            state.sessions[index].slot = Slot::Cancelling {
                turn,
                session: session.clone(),
                waiting: asked,
            };
            let mut sends = vec![Send::Cancel(CancelNotification::new(session))];
            sends.extend(cancel_questions(state, id));
            sends
        }
    }
}

/// A turn begins: sent in its session, which moves to the end of the list.
fn begin(state: &mut State, session: SessionId, asked: Arc<[ContentBlock]>) -> Vec<Send> {
    let id = TurnId(state.next);
    state.next += 1;
    state
        .sessions
        .retain(|entry| entry.id.as_ref() != Some(&session));
    let request = PromptRequest::new(session.clone(), asked.to_vec());
    admit(
        state,
        Session {
            id: Some(session.clone()),
            slot: Slot::Running {
                turn: Turn {
                    id,
                    session: Some(session),
                    asked,
                    said: Log::default(),
                    state: TurnState::Running,
                },
            },
        },
    );
    vec![Send::Prompt(id, request)]
}

/// Never shown: it stands only while a slot is rebuilt.
const PLACEHOLDER: TurnId = TurnId(u64::MAX);

/// A turn that stands in a slot only while the slot is rebuilt.
fn placeholder(session: Option<&SessionId>) -> Turn {
    Turn {
        id: PLACEHOLDER,
        session: session.cloned(),
        asked: Arc::from(Vec::new()),
        said: Log::default(),
        state: TurnState::Running,
    }
}

fn in_flight<'a>(state: &'a mut State, session: &SessionId) -> Option<&'a mut Turn> {
    state
        .sessions
        .iter_mut()
        .find(|entry| entry.id.as_ref() == Some(session))
        .and_then(|entry| entry.slot.in_flight())
}

fn heard(state: &mut State, event: Event) -> Vec<Send> {
    match event {
        Event::Updated(notification) => {
            let notification = *notification;
            if let Some(turn) = in_flight(state, &notification.session_id) {
                turn.said.push(Said::Update(Box::new(notification.update)));
            }
            Vec::new()
        }
        Event::Unnamed(Some(session), raw) => {
            if let Some(turn) = in_flight(state, &session) {
                turn.said.push(Said::Unnamed(raw));
            }
            Vec::new()
        }
        Event::Asked(id, request) => asked(state, id, *request),
        Event::Left => {
            let mut stopped = Vec::new();
            for entry in &mut state.sessions {
                let slot =
                    std::mem::replace(&mut entry.slot, Slot::Idle(placeholder(entry.id.as_ref())));
                // Every turn, ended or not, is over: there is nobody to
                // send anything to. One that failed keeps why: Agent Link
                // answers what is waiting `Unanswered` before `Left`, so a
                // failure can come just before it.
                let (mut turn, waiting) = match slot {
                    Slot::Running { turn } | Slot::Idle(turn) => (turn, None),
                    Slot::Cancelling {
                        turn,
                        session,
                        waiting,
                    } => (turn, Some((session, waiting))),
                };
                if !matches!(turn.state, TurnState::Failed(_)) {
                    turn.state = TurnState::AgentGone;
                }
                entry.slot = Slot::Idle(turn);
                if let Some((session, waiting)) = waiting {
                    stopped.push((Some(session), waiting));
                }
            }
            // Built one at a time, admitted together: two sessions' prompts
            // stopped by the same `Left` are siblings, neither forgetting
            // the other (`admit_many`). Nothing waiting: nothing to admit,
            // and no forgetting is triggered by `Left` on its own.
            if !stopped.is_empty() {
                let failed = stopped
                    .into_iter()
                    .map(|(session, waiting)| {
                        failed_turn(state, session, waiting, Failure::AgentStopped)
                    })
                    .collect::<Vec<_>>();
                admit_many(state, failed);
            }
            // Withdrawn, never answered: nobody is left to receive one.
            state.questions.clear();
            Vec::new()
        }
        Event::Ready(_) | Event::Unnamed(None, _) => Vec::new(),
    }
}

fn asked(state: &mut State, id: RequestId, request: RequestPermissionRequest) -> Vec<Send> {
    if state.questions.iter().any(|open| open.id == id) {
        // Already standing: it has its one answer coming.
        return Vec::new();
    }
    let running = state
        .sessions
        .iter()
        .find(|entry| entry.id.as_ref() == Some(&request.session_id))
        .and_then(|entry| match &entry.slot {
            Slot::Running { turn } => Some(turn.id),
            Slot::Idle(_) | Slot::Cancelling { .. } => None,
        });
    let Some(turn) = running else {
        // No running turn for a person to be deciding about.
        return vec![cancelled(id)];
    };
    if !declinable(&request) {
        // No way to say no: the only honest answer is the undecided one.
        return vec![cancelled(id)];
    }
    state.questions.push(Open {
        id,
        turn,
        offered: request
            .options
            .iter()
            .map(|option| option.option_id.clone())
            .collect(),
        request: Arc::new(request),
    });
    Vec::new()
}

/// Whether a request offers a way to decline, by ACP's own kind: a kind
/// this build does not know might mean anything.
fn declinable(request: &RequestPermissionRequest) -> bool {
    request.options.iter().any(|option| {
        matches!(
            option.kind,
            PermissionOptionKind::RejectOnce | PermissionOptionKind::RejectAlways
        )
    })
}

/// A prompt's reply ends the turn it was sent for, found by the id bound
/// when it was sent, never by its session.
fn replied(state: &mut State, turn: TurnId, reply: Reply) -> Vec<Send> {
    let Some(index) = state
        .sessions
        .iter()
        .position(|entry| entry.slot.in_flight_id() == Some(turn))
    else {
        return Vec::new();
    };
    let slot = std::mem::replace(
        &mut state.sessions[index].slot,
        Slot::Idle(placeholder(None)),
    );
    let (mut ended, waiting) = match slot {
        Slot::Running { turn, .. } | Slot::Idle(turn) => (turn, None),
        Slot::Cancelling {
            turn,
            session,
            waiting,
        } => (turn, Some((session, waiting))),
    };
    let how = match reply {
        Reply::Answered(answer) => {
            if let AgentResponse::PromptResponse(response) = *answer {
                TurnState::Ended(response.stop_reason)
            } else {
                // Read, but not as what a prompt answers: this build cannot
                // say what it holds, so only the fact that it failed, never
                // the answer itself, reaches `said`.
                ended.said.push(Said::Failed(Failure::Unreadable));
                TurnState::Failed(Failure::Unreadable)
            }
        }
        Reply::Unnamed(raw) => {
            ended.said.push(Said::Unnamed(raw));
            TurnState::Failed(Failure::Unreadable)
        }
        Reply::Refused(error) => {
            let why = Failure::refused(&error);
            ended.said.push(Said::Failed(why.clone()));
            TurnState::Failed(why)
        }
        Reply::Unanswered => TurnState::AgentGone,
    };
    let gone = how == TurnState::AgentGone;
    // A superseded turn stays superseded: that is how it ended for a
    // person, whatever the agent answered the cancelled prompt with.
    if ended.state == TurnState::Running {
        ended.state = how;
    }
    state.sessions[index].slot = Slot::Idle(ended);
    // An agent that never answered is gone: its questions for this turn are
    // withdrawn, not answered into a link that already forgot them.
    let mut sends = if gone {
        drop_questions(state, turn);
        Vec::new()
    } else {
        cancel_questions(state, turn)
    };
    // An agent that never answered has gone: the waiting prompt is not
    // sent, and is shown as what it came to.
    if let Some((session, waiting)) = waiting {
        if gone {
            unsent(state, Some(session), waiting, Failure::AgentStopped);
        } else {
            sends.extend(begin(state, session, waiting));
        }
    }
    sends
}

/// A prompt never sent, shown as a turn that failed with why: the latest
/// begun, so it is the one drawn. In no session, it replaces the last
/// prompt no session took.
fn unsent(state: &mut State, session: Option<SessionId>, asked: Arc<[ContentBlock]>, why: Failure) {
    let entry = failed_turn(state, session, asked, why);
    admit(state, entry);
}

/// A prompt never sent, as a turn that failed with why: built and its
/// session's stale entry dropped, but not yet admitted — so several can be
/// built before any of them can forget another.
fn failed_turn(
    state: &mut State,
    session: Option<SessionId>,
    asked: Arc<[ContentBlock]>,
    why: Failure,
) -> Session {
    let id = TurnId(state.next);
    state.next += 1;
    state.sessions.retain(|entry| entry.id != session);
    Session {
        id: session.clone(),
        slot: Slot::Idle(Turn {
            id,
            session,
            asked,
            said: Log::default(),
            state: TurnState::Failed(why),
        }),
    }
}

/// Where every new turn is minted: pushed onto what is held, then forgotten
/// down to what a screen can still show. The only place `state.sessions`
/// grows.
fn admit(state: &mut State, entry: Session) {
    admit_many(state, vec![entry]);
}

/// Several new turns minted by the same event — the agent leaving with more
/// than one session's prompt waiting — admitted together: `forget` treats
/// the whole batch as this round's latest, so none of them forgets a
/// sibling minted alongside it, only turns admitted in an earlier round.
fn admit_many(state: &mut State, entries: Vec<Session>) {
    let admitted = entries.len();
    state.sessions.extend(entries);
    forget(state, admitted);
}

/// Only what a screen can still be shown is kept: every turn the agent is
/// still answering, and the `latest` most recently admitted — one for an
/// ordinary turn, more for several minted together by [`admit_many`]. Run
/// after every admission, the only time `state.sessions` grows, since that
/// is the only time an ended turn stops being among the latest.
fn forget(state: &mut State, latest: usize) {
    let boundary = state.sessions.len().saturating_sub(latest);
    let mut index = 0;
    state.sessions.retain(|entry| {
        let keep = index >= boundary || entry.slot.in_flight_id().is_some();
        index += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use agent_client_protocol_schema::v1::{
        AgentResponse, ContentChunk, PermissionOption, PermissionOptionKind, PromptResponse,
        RequestPermissionRequest, SessionNotification, SessionUpdate, SetSessionModeResponse,
        StopReason, ToolCallUpdate, ToolCallUpdateFields,
    };
    use srava_agent_link::Raw;
    use srava_agent_link::link::Error;

    use super::*;
    use crate::contract::{ErrorCode, Failure, PermissionOptionId, Unopened};

    fn s(name: &str) -> SessionId {
        SessionId::new(name)
    }

    fn prompt(session: &str, words: &str) -> Input {
        Input::Prompt(s(session), Arc::from(vec![ContentBlock::from(words)]))
    }

    fn chunk(words: &str) -> SessionUpdate {
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    fn update(session: &str, words: &str) -> Input {
        Input::Event(Event::Updated(Box::new(SessionNotification::new(
            s(session),
            chunk(words),
        ))))
    }

    fn question(session: &str, options: Vec<PermissionOption>) -> Box<RequestPermissionRequest> {
        Box::new(RequestPermissionRequest::new(
            s(session),
            ToolCallUpdate::new("tc", ToolCallUpdateFields::new()),
            options,
        ))
    }

    fn allow_or_reject() -> Vec<PermissionOption> {
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
        ]
    }

    fn asked(id: i64, session: &str) -> Input {
        Input::Event(Event::Asked(
            RequestId::Number(id),
            question(session, allow_or_reject()),
        ))
    }

    fn ended(turn: TurnId, reason: StopReason) -> Input {
        Input::Reply(
            turn,
            Reply::Answered(Box::new(AgentResponse::PromptResponse(
                PromptResponse::new(reason),
            ))),
        )
    }

    fn choose(id: i64, option: &str) -> Input {
        Input::Action(Action::Choose(
            RequestId::Number(id),
            PermissionOptionId::new(option),
        ))
    }

    /// The turn a sent prompt names.
    fn sent_turn(sends: &[Send]) -> TurnId {
        sends
            .iter()
            .find_map(|send| match send {
                Send::Prompt(turn, _) => Some(*turn),
                _ => None,
            })
            .expect("a prompt was sent")
    }

    fn prompts(sends: &[Send]) -> Vec<(SessionId, Vec<ContentBlock>)> {
        sends
            .iter()
            .filter_map(|send| match send {
                Send::Prompt(_, request) => {
                    Some((request.session_id.clone(), request.prompt.clone()))
                }
                _ => None,
            })
            .collect()
    }

    fn cancels(sends: &[Send]) -> Vec<SessionId> {
        sends
            .iter()
            .filter_map(|send| match send {
                Send::Cancel(cancel) => Some(cancel.session_id.clone()),
                _ => None,
            })
            .collect()
    }

    fn answers(sends: &[Send]) -> Vec<(RequestId, RequestPermissionOutcome)> {
        sends
            .iter()
            .filter_map(|send| match send {
                Send::Answer(id, response) => Some((id.clone(), response.outcome.clone())),
                _ => None,
            })
            .collect()
    }

    fn selected(option: &str) -> RequestPermissionOutcome {
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option.to_owned()))
    }

    fn turn_of<'a>(state: &'a State, session: &str) -> &'a Turn {
        state
            .sessions
            .iter()
            .find(|entry| entry.id == Some(s(session)))
            .map(|entry| entry.slot.turn())
            .expect("the session has a turn")
    }

    /// A turn running in `session`, and the id its reply will come under.
    fn running(state: &mut State, session: &str) -> TurnId {
        sent_turn(&step(state, prompt(session, "what is this")))
    }

    /// The prompt's words and the tool a question is about reach no log:
    /// every type that holds them names only its shape.
    #[test]
    fn a_persons_words_and_the_agents_question_never_reach_debug() {
        let mut state = State::default();
        let input = prompt("s1", "my secret question");
        assert!(!format!("{input:?}").contains("secret"), "Input");
        let sends = step(&mut state, input);
        assert!(!format!("{sends:?}").contains("secret"), "Send");
        step(
            &mut state,
            Input::Event(Event::Asked(
                RequestId::Number(1),
                Box::new(RequestPermissionRequest::new(
                    s("s1"),
                    ToolCallUpdate::new(
                        "tc",
                        ToolCallUpdateFields::new().title("rm -rf my-private-dir".to_owned()),
                    ),
                    allow_or_reject(),
                )),
            )),
        );
        step(&mut state, prompt("s1", "another secret"));

        let shown = format!("{state:?}");
        assert!(!shown.contains("secret"), "State: {shown}");
        assert!(!shown.contains("private"), "State: {shown}");
    }

    #[test]
    fn a_prompt_for_an_idle_session_is_sent_there_and_runs() {
        let mut state = State::default();

        let sends = step(&mut state, prompt("s1", "what is this"));

        assert_eq!(
            prompts(&sends),
            vec![(s("s1"), vec![ContentBlock::from("what is this")])]
        );
        assert_eq!(turn_of(&state, "s1").state, TurnState::Running);
    }

    #[test]
    fn consent_a_choice_of_an_offered_option_answers_it_once() {
        let mut state = State::default();
        running(&mut state, "s1");
        assert!(
            step(&mut state, asked(1, "s1")).is_empty(),
            "asked a person"
        );

        let first = step(&mut state, choose(1, "allow"));
        let second = step(&mut state, choose(1, "reject"));

        assert_eq!(
            answers(&first),
            vec![(RequestId::Number(1), selected("allow"))]
        );
        assert!(answers(&second).is_empty(), "answered twice");
    }

    #[test]
    fn consent_a_choice_never_offered_is_answered_cancelled() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        let sends = step(&mut state, choose(1, "something_nobody_was_shown"));

        assert_eq!(
            answers(&sends),
            vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)]
        );
    }

    #[test]
    fn consent_a_question_with_no_way_to_decline_is_answered_cancelled_unasked() {
        let mut state = State::default();
        running(&mut state, "s1");

        let sends = step(
            &mut state,
            Input::Event(Event::Asked(
                RequestId::Number(1),
                question(
                    "s1",
                    vec![PermissionOption::new(
                        "go",
                        "Reject",
                        PermissionOptionKind::AllowOnce,
                    )],
                ),
            )),
        );

        assert_eq!(
            answers(&sends),
            vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)]
        );
        assert!(state.questions.is_empty(), "a person was asked");
    }

    #[test]
    fn consent_a_question_for_a_session_with_no_turn_running_is_answered_cancelled() {
        let mut state = State::default();
        running(&mut state, "s1");

        for session in ["s2", "never"] {
            let sends = step(&mut state, asked(1, session));
            assert_eq!(
                answers(&sends),
                vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)],
                "a question for {session} was put to a person"
            );
        }
    }

    #[test]
    fn consent_a_question_for_a_superseded_turn_is_answered_cancelled() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, prompt("s1", "never mind"));

        let sends = step(&mut state, asked(1, "s1"));

        assert_eq!(
            answers(&sends),
            vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)]
        );
    }

    #[test]
    fn consent_a_dismissed_question_is_answered_cancelled() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        let dismissed = step(
            &mut state,
            Input::Action(Action::Dismiss(RequestId::Number(1))),
        );
        assert_eq!(
            answers(&dismissed),
            vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)]
        );

        let end = step(&mut state, ended(turn, StopReason::EndTurn));
        assert!(answers(&end).is_empty(), "answered twice");
    }

    #[test]
    fn consent_a_choice_after_a_dismissal_answers_nothing() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));
        step(
            &mut state,
            Input::Action(Action::Dismiss(RequestId::Number(1))),
        );

        assert!(step(&mut state, choose(1, "allow")).is_empty());
    }

    #[test]
    fn consent_dismissing_a_question_not_standing_answers_nothing() {
        let mut state = State::default();
        running(&mut state, "s1");

        let sends = step(
            &mut state,
            Input::Action(Action::Dismiss(RequestId::Number(9))),
        );

        assert!(answers(&sends).is_empty());
    }

    #[test]
    fn consent_a_turn_ending_answers_its_questions_cancelled() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        let sends = step(&mut state, prompt("s1", "never mind"));

        assert_eq!(
            answers(&sends),
            vec![(RequestId::Number(1), RequestPermissionOutcome::Cancelled)]
        );
        assert!(state.questions.is_empty());
    }

    #[test]
    fn consent_a_question_standing_when_the_agent_leaves_is_withdrawn_unanswered() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        let sends = step(&mut state, Input::Event(Event::Left));

        assert!(answers(&sends).is_empty(), "nobody is left to answer");
        assert!(state.questions.is_empty(), "the question is still up");
    }

    /// Agent Link answers every request `Unanswered` before it reports
    /// `Left` (`agent-link/docs/design.md` §2, "Every request gets one
    /// reply"), so a question standing for a turn whose prompt comes back
    /// `Unanswered` has nobody left to receive an answer, same as one still
    /// standing when `Left` itself arrives: it must be dropped, not
    /// answered `Cancelled` into a link that has already forgotten it.
    #[test]
    fn consent_a_question_standing_when_the_prompt_is_never_answered_is_withdrawn_unanswered() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        let unanswered = step(&mut state, Input::Reply(turn, Reply::Unanswered));
        assert!(answers(&unanswered).is_empty(), "nobody is left to answer");

        let left = step(&mut state, Input::Event(Event::Left));
        assert!(answers(&left).is_empty(), "nobody is left to answer");
        assert!(state.questions.is_empty(), "the question is still up");
    }

    #[test]
    fn consent_a_second_choice_answers_nothing() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));
        step(&mut state, choose(1, "reject"));

        assert!(step(&mut state, choose(1, "allow")).is_empty());
    }

    #[test]
    fn attribution_an_update_joins_its_sessions_running_turn() {
        let mut state = State::default();
        running(&mut state, "s1");

        step(&mut state, update("s1", "here"));

        assert_eq!(
            &*turn_of(&state, "s1").said,
            &[Said::Update(Box::new(chunk("here")))]
        );
    }

    #[test]
    fn attribution_the_tail_of_a_superseded_turn_stays_its_own() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "never mind"));

        step(&mut state, update("s1", "the tail"));
        assert_eq!(
            &*turn_of(&state, "s1").said,
            &[Said::Update(Box::new(chunk("the tail")))],
            "the tail left the turn it belongs to"
        );

        let next = sent_turn(&step(&mut state, ended(first, StopReason::Cancelled)));
        step(&mut state, update("s1", "the answer"));
        assert_ne!(next, first);
        assert_eq!(
            &*turn_of(&state, "s1").said,
            &[Said::Update(Box::new(chunk("the answer")))],
            "the old tail joined the new turn"
        );
    }

    #[test]
    fn attribution_an_update_for_a_session_with_no_turn_running_is_not_shown() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");
        step(&mut state, ended(turn, StopReason::EndTurn));

        step(&mut state, update("s1", "later"));
        step(&mut state, update("s2", "elsewhere"));

        assert!(turn_of(&state, "s1").said.is_empty());
        assert_eq!(
            state.sessions.len(),
            1,
            "a session with no prompt got a turn"
        );
    }

    #[test]
    fn attribution_a_turn_keeps_its_session_while_another_session_is_prompted() {
        let mut state = State::default();
        running(&mut state, "s1");

        let sends = step(&mut state, prompt("s2", "and this"));
        step(&mut state, update("s1", "for the first"));

        assert!(
            cancels(&sends).is_empty(),
            "the other session's turn was cancelled"
        );
        assert_eq!(turn_of(&state, "s1").state, TurnState::Running);
        assert_eq!(
            &*turn_of(&state, "s1").said,
            &[Said::Update(Box::new(chunk("for the first")))]
        );
        assert!(turn_of(&state, "s2").said.is_empty());
    }

    #[test]
    fn attribution_a_reply_ends_the_turn_it_was_sent_for_not_a_later_one() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "never mind"));
        let second = sent_turn(&step(&mut state, ended(first, StopReason::Cancelled)));

        // The first prompt's reply, arriving again, is not the second's.
        step(&mut state, ended(first, StopReason::EndTurn));

        assert_eq!(turn_of(&state, "s1").state, TurnState::Running);
        step(&mut state, ended(second, StopReason::EndTurn));
        assert_eq!(
            turn_of(&state, "s1").state,
            TurnState::Ended(StopReason::EndTurn)
        );
    }

    #[test]
    fn one_turn_a_prompt_during_a_turn_cancels_it_and_waits() {
        let mut state = State::default();
        running(&mut state, "s1");

        let sends = step(&mut state, prompt("s1", "never mind"));

        assert_eq!(cancels(&sends), vec![s("s1")]);
        assert!(
            prompts(&sends).is_empty(),
            "sent into a session with a turn"
        );
        assert_eq!(turn_of(&state, "s1").state, TurnState::Superseded);
    }

    #[test]
    fn one_turn_the_waiting_prompt_is_sent_when_the_cancelled_one_is_answered() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "never mind"));

        let sends = step(&mut state, ended(first, StopReason::Cancelled));

        assert_eq!(
            prompts(&sends),
            vec![(s("s1"), vec![ContentBlock::from("never mind")])]
        );
        assert_eq!(turn_of(&state, "s1").state, TurnState::Running);
    }

    #[test]
    fn one_turn_the_waiting_prompt_is_sent_in_the_session_it_was_given_for() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        running(&mut state, "s2");
        step(&mut state, prompt("s1", "waiting"));

        let sends = step(&mut state, ended(first, StopReason::Cancelled));

        assert_eq!(
            prompts(&sends),
            vec![(s("s1"), vec![ContentBlock::from("waiting")])]
        );
    }

    #[test]
    fn one_turn_a_later_prompt_replaces_the_waiting_one() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "second"));
        let third = step(&mut state, prompt("s1", "third"));
        assert!(cancels(&third).is_empty(), "cancelled twice");

        let sends = step(&mut state, ended(first, StopReason::Cancelled));

        assert_eq!(
            prompts(&sends),
            vec![(s("s1"), vec![ContentBlock::from("third")])]
        );
    }

    #[test]
    fn carried_everything_sent_for_a_turn_reaches_its_said_in_order() {
        let mut state = State::default();
        running(&mut state, "s1");
        let raw = Raw::new("session/update", serde_json::json!({"strange": true}));

        step(&mut state, update("s1", "one"));
        step(
            &mut state,
            Input::Event(Event::Unnamed(Some(s("s1")), raw.clone())),
        );
        step(&mut state, update("s1", "two"));

        assert_eq!(
            &*turn_of(&state, "s1").said,
            &[
                Said::Update(Box::new(chunk("one"))),
                Said::Unnamed(raw),
                Said::Update(Box::new(chunk("two")))
            ]
        );
    }

    #[test]
    fn carried_an_unreadable_answer_reaches_said() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");
        let raw = Raw::new("session/prompt", serde_json::json!({"no": "stopReason"}));

        step(&mut state, Input::Reply(turn, Reply::Unnamed(raw.clone())));

        let shown = turn_of(&state, "s1");
        assert_eq!(&*shown.said, &[Said::Unnamed(raw)]);
        assert!(matches!(shown.state, TurnState::Failed(_)));
    }

    #[test]
    fn a_refused_prompt_fails_with_its_code_and_message() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");

        step(
            &mut state,
            Input::Reply(turn, Reply::Refused(Error::new(-32000, "too large"))),
        );

        assert_eq!(
            turn_of(&state, "s1").state,
            TurnState::Failed(Failure::Refused {
                code: ErrorCode::from(-32000),
                message: "too large".to_owned(),
            })
        );
    }

    /// Nothing the agent sends is lost: a refusal is the agent's last word
    /// for the turn, so it reaches `said` too, worded the same privacy-safe
    /// way as the turn's own `state` (`Failure::refused`), never its data.
    #[test]
    fn carried_a_refused_prompts_error_reaches_said() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");

        step(
            &mut state,
            Input::Reply(turn, Reply::Refused(Error::new(-32000, "too large"))),
        );

        let why = Failure::Refused {
            code: ErrorCode::from(-32000),
            message: "too large".to_owned(),
        };
        assert_eq!(&*turn_of(&state, "s1").said, &[Said::Failed(why)]);
    }

    /// An answer that read, but not as the shape a prompt answers, is the
    /// agent's last word for the turn all the same: it reaches `said` as a
    /// worded failure, never the answer itself, which this build read as
    /// some other request's shape and may hold anything.
    #[test]
    fn carried_an_answer_that_is_not_a_prompt_response_reaches_said() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");

        step(
            &mut state,
            Input::Reply(
                turn,
                Reply::Answered(Box::new(AgentResponse::SetSessionModeResponse(
                    SetSessionModeResponse::new(),
                ))),
            ),
        );

        let shown = turn_of(&state, "s1");
        assert_eq!(&*shown.said, &[Said::Failed(Failure::Unreadable)]);
        assert_eq!(shown.state, TurnState::Failed(Failure::Unreadable));
    }

    #[test]
    fn a_failures_debug_names_its_code_never_the_agents_words() {
        let mut error = Error::new(-32000, "my private words");
        error.data = Some(serde_json::json!({"prompt": "a person's words"}));

        let shown = format!("{:?}", TurnState::Failed(Failure::refused(&error)));

        assert!(
            !shown.contains("private") && !shown.contains("person"),
            "{shown}"
        );
        assert!(shown.contains("32000"), "{shown}");
    }

    #[test]
    fn the_agent_leaving_makes_every_turn_agent_gone() {
        let mut state = State::default();
        running(&mut state, "s1");
        let done = running(&mut state, "s2");
        step(&mut state, ended(done, StopReason::EndTurn));

        step(&mut state, Input::Event(Event::Left));

        assert_eq!(turn_of(&state, "s1").state, TurnState::AgentGone);
        assert_eq!(turn_of(&state, "s2").state, TurnState::AgentGone);
    }

    /// Agent Link answers every request `Unanswered` before it reports
    /// `Left`, so a prompt waiting behind a cancelled one must not go out to
    /// an agent that has gone.
    #[test]
    fn one_turn_a_waiting_prompt_is_not_sent_when_the_cancelled_one_is_never_answered() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "waiting"));

        let sends = step(&mut state, Input::Reply(first, Reply::Unanswered));

        assert!(prompts(&sends).is_empty(), "sent to an agent that left");
    }

    fn asked_words(turn: &Turn) -> Vec<ContentBlock> {
        turn.asked.to_vec()
    }

    #[test]
    fn one_turn_a_waiting_prompt_the_agent_never_took_is_shown_failed() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "waiting"));

        step(&mut state, Input::Reply(first, Reply::Unanswered));

        let shown = turn_of(&state, "s1");
        assert_eq!(shown.state, TurnState::Failed(Failure::AgentStopped));
        assert_eq!(asked_words(shown), vec![ContentBlock::from("waiting")]);
        assert_ne!(shown.id, first, "the waiting prompt is its own turn");
    }

    #[test]
    fn one_turn_a_waiting_prompt_when_the_agent_leaves_is_shown_failed() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, prompt("s1", "waiting"));

        let sends = step(&mut state, Input::Event(Event::Left));

        assert!(prompts(&sends).is_empty(), "the waiting prompt was sent");
        let shown = turn_of(&state, "s1");
        assert_eq!(shown.state, TurnState::Failed(Failure::AgentStopped));
        assert_eq!(asked_words(shown), vec![ContentBlock::from("waiting")]);
    }

    /// Two sessions each with a prompt waiting behind a cancelled turn: the
    /// agent leaving fails both, in the same `Event::Left`. Turn View's own
    /// promise — "every turn in flight is shown, the turn most recently
    /// begun, and any that ended since it began" (`turn-view/docs/design.md`
    /// §4) — must not let the second minted turn forget the first: they
    /// were minted together, not one after the other.
    #[test]
    fn one_turn_two_waiting_prompts_when_the_agent_leaves_are_both_shown_failed() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, prompt("s1", "waiting one"));
        running(&mut state, "s2");
        step(&mut state, prompt("s2", "waiting two"));

        step(&mut state, Input::Event(Event::Left));

        let first = turn_of(&state, "s1");
        assert_eq!(first.state, TurnState::Failed(Failure::AgentStopped));
        assert_eq!(asked_words(first), vec![ContentBlock::from("waiting one")]);
        let second = turn_of(&state, "s2");
        assert_eq!(second.state, TurnState::Failed(Failure::AgentStopped));
        assert_eq!(asked_words(second), vec![ContentBlock::from("waiting two")]);
    }

    #[test]
    fn one_turn_a_prompt_the_agent_stopped_before_sending_is_the_latest_shown() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        running(&mut state, "s2");
        step(&mut state, prompt("s1", "waiting"));

        step(&mut state, Input::Reply(first, Reply::Unanswered));

        let last = crate::showing::turns(&state).pop().expect("a turn");
        assert_eq!(last.state, TurnState::Failed(Failure::AgentStopped));
    }

    /// Agent Link's own order when the agent leaves: every request still
    /// waiting is answered `Unanswered`, then `Left` is reported. What a
    /// failure said survives the `Left` that follows it.
    #[test]
    fn one_turn_a_waiting_prompt_the_agent_never_took_stays_failed_when_left_follows() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, prompt("s1", "waiting"));

        step(&mut state, Input::Reply(first, Reply::Unanswered));
        step(&mut state, Input::Event(Event::Left));

        let states: Vec<_> = crate::showing::turns(&state)
            .into_iter()
            .map(|turn| turn.state)
            .collect();
        assert_eq!(states, vec![TurnState::Failed(Failure::AgentStopped)]);
    }

    #[test]
    fn addressing_a_prompt_no_session_took_stays_failed_when_left_follows() {
        let mut state = State::default();
        step(&mut state, unsent_input("nowhere", Unopened::AgentGone));

        step(&mut state, Input::Event(Event::Left));

        let shown = crate::showing::turns(&state).pop().expect("a turn");
        assert_eq!(
            shown.state,
            TurnState::Failed(Failure::Unopened(Unopened::AgentGone))
        );
    }

    #[test]
    fn a_turn_that_ended_before_the_latest_began_is_not_kept() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, update("s1", "a long answer"));
        step(&mut state, ended(first, StopReason::EndTurn));
        let still = running(&mut state, "s2");
        running(&mut state, "s3");

        let kept: Vec<_> = crate::showing::turns(&state)
            .into_iter()
            .map(|turn| turn.id)
            .collect();
        assert_eq!(kept.len(), 2, "s1's ended turn is still held");
        assert_eq!(kept[0], still, "a turn in flight was dropped");
    }

    #[test]
    fn a_turn_that_ends_after_a_later_one_began_is_kept_until_the_next_begins() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        running(&mut state, "s2");

        step(&mut state, ended(first, StopReason::EndTurn));

        assert_eq!(
            crate::showing::turns(&state).len(),
            2,
            "s1's ended turn is gone"
        );
        assert_eq!(
            turn_of(&state, "s1").state,
            TurnState::Ended(StopReason::EndTurn)
        );
    }

    #[test]
    fn a_prompt_the_agent_never_answered_is_agent_gone() {
        let mut state = State::default();
        let turn = running(&mut state, "s1");

        step(&mut state, Input::Reply(turn, Reply::Unanswered));

        assert_eq!(turn_of(&state, "s1").state, TurnState::AgentGone);
    }

    fn unsent_input(words: &str, why: Unopened) -> Input {
        Input::Unsent(Arc::from(vec![ContentBlock::from(words)]), why)
    }

    #[test]
    fn addressing_a_prompt_no_session_took_is_shown_failed_with_why() {
        let mut state = State::default();

        let sends = step(&mut state, unsent_input("hi", Unopened::AgentGone));

        assert!(sends.is_empty(), "sent without a session");
        let shown = crate::showing::turns(&state).pop().expect("a turn");
        assert_eq!(shown.session, None);
        assert_eq!(
            shown.state,
            TurnState::Failed(Failure::Unopened(Unopened::AgentGone))
        );
        assert_eq!(shown.asked.to_vec(), vec![ContentBlock::from("hi")]);
    }

    #[test]
    fn addressing_each_prompt_no_session_took_is_its_own_turn() {
        let mut state = State::default();
        step(&mut state, unsent_input("one", Unopened::AgentGone));
        let first = crate::showing::turns(&state).pop().expect("a turn").id;

        step(&mut state, unsent_input("two", Unopened::AgentGone));

        let shown = crate::showing::turns(&state);
        assert_eq!(shown.len(), 1, "no session holds only its latest");
        assert_ne!(shown[0].id, first);
        assert_eq!(shown[0].asked.to_vec(), vec![ContentBlock::from("two")]);
    }

    #[test]
    fn addressing_a_prompt_no_session_took_drops_the_ended_turns_before_it() {
        let mut state = State::default();
        let first = running(&mut state, "s1");
        step(&mut state, ended(first, StopReason::EndTurn));

        step(&mut state, unsent_input("nowhere", Unopened::AgentGone));

        let shown = crate::showing::turns(&state);
        assert_eq!(shown.len(), 1, "s1's ended turn is still held");
        assert_eq!(shown[0].session, None);
    }

    #[test]
    fn consent_a_question_asked_again_while_standing_is_answered_once() {
        let mut state = State::default();
        running(&mut state, "s1");
        step(&mut state, asked(1, "s1"));

        assert!(
            step(&mut state, asked(1, "s1")).is_empty(),
            "answered on repeat"
        );
        assert_eq!(state.questions.len(), 1, "put twice");
        assert_eq!(
            answers(&step(&mut state, choose(1, "allow"))),
            vec![(RequestId::Number(1), selected("allow"))]
        );
        assert!(step(&mut state, choose(1, "allow")).is_empty());
    }

    #[test]
    fn attribution_what_names_no_session_reaches_no_turn() {
        let mut state = State::default();
        running(&mut state, "s1");
        let raw = Raw::new("_vendor/note", serde_json::json!({"about": "nothing"}));

        step(&mut state, Input::Event(Event::Unnamed(None, raw)));

        assert!(turn_of(&state, "s1").said.is_empty());
    }
}
