//! Turn View's questions: a card for a permission request, and the
//! questions standing on it while nobody has answered them.
//!
//! This module holds no window. Rendering is behind [`Present`], so every
//! rule below is reachable with no screen present — which is the only reason
//! any of it can be tested at all.

use core::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol_schema::rpc::RequestId;
use agent_client_protocol_schema::v1::{
    PermissionOption, PermissionOptionId, PermissionOptionKind, RequestPermissionRequest,
    ToolCallUpdateFields,
};
use srava_turn_view::Emit;
use srava_turn_view::{Action, Question, QuestionScreen, SessionId};

use super::{Card, Offered, Subject};

/// What the consent card draws with.
///
/// Returns nothing. Asking must not block while a person decides, so `ask`
/// puts a question up and returns immediately — the answer arrives later, as
/// its own input.
pub trait Present: Send + Sync {
    /// Put a question up, offering exactly `options` and nothing else.
    ///
    /// The strings are what the request carried, in the order it carried
    /// them. A card that adds one is harmless — the turn re-checks every
    /// answer against what it offered — but a card that drops one has
    /// removed a person's way of saying no, and nothing downstream can
    /// notice.
    fn ask(
        &self,
        id: &RequestId,
        session: &SessionId,
        request: &RequestPermissionRequest,
        options: &[PermissionOptionId],
    );

    /// Take a question down. Called when the question no longer has anyone to
    /// answer it, and once for each `ask` that a person did answer.
    fn withdraw(&self, id: &RequestId);
}

/// The card for a permission request the session named `session` asks,
/// offering exactly `options`.
///
/// Labels come from the request; the ids come from what `ask` was told to
/// offer. Where a label is missing the id is shown, because a button with no
/// text is a choice a person cannot make. None is added and none is dropped.
pub fn card_of(
    session: &str,
    request: &RequestPermissionRequest,
    options: &[PermissionOptionId],
) -> Card {
    let fields = &request.tool_call.fields;

    let kinds: Vec<Option<PermissionOptionKind>> = options
        .iter()
        .map(|id| described(request, id).map(|option| option.kind))
        .collect();
    let primary = primary(&kinds);
    let declines = decline(&kinds).map(|index| options[index].to_string());

    let choices = options
        .iter()
        .enumerate()
        .map(|(index, id)| Offered {
            id: id.to_string(),
            label: described(request, id)
                .map_or_else(|| id.to_string(), |option| option.name.clone()),
            primary: primary == Some(index),
        })
        .collect();

    Card {
        session: Some(session.to_owned()),
        subject: Subject::Command(
            question(
                fields.title.as_deref().unwrap_or_default(),
                command_of(fields),
            )
            .to_owned(),
        ),
        explanation: explanation(description_of(fields)),
        choices,
        declines,
    }
}

/// The request's own description of an option it offered, if it has one.
fn described<'a>(
    request: &'a RequestPermissionRequest,
    id: &PermissionOptionId,
) -> Option<&'a PermissionOption> {
    request
        .options
        .iter()
        .find(|option| &option.option_id == id)
}

/// The first way to allow, by the protocol's own kind — never by the label,
/// which is prose an agent wrote. `None` when nothing offered allows.
pub fn primary(kinds: &[Option<PermissionOptionKind>]) -> Option<usize> {
    kinds.iter().position(|kind| {
        matches!(
            kind,
            Some(PermissionOptionKind::AllowOnce | PermissionOptionKind::AllowAlways)
        )
    })
}

/// The option Escape answers with: the first `RejectOnce`, else the first
/// `RejectAlways`, by the protocol's own kind. `None` when nothing offered
/// declines — Escape then does nothing, because a key must not select a
/// choice the request did not offer as a way to say no.
pub fn decline(kinds: &[Option<PermissionOptionKind>]) -> Option<usize> {
    let first = |wanted: PermissionOptionKind| kinds.iter().position(|kind| *kind == Some(wanted));
    first(PermissionOptionKind::RejectOnce).or_else(|| first(PermissionOptionKind::RejectAlways))
}

/// Prose an agent wrote, or nothing: whitespace is not an explanation.
pub fn explanation(prose: Option<&str>) -> Option<String> {
    prose
        .map(str::trim)
        .filter(|prose| !prose.is_empty())
        .map(str::to_owned)
}

/// What to put in front of a person: the call's own command when the title
/// does not already carry it, the title otherwise.
fn question<'a>(title: &'a str, command: Option<&'a str>) -> &'a str {
    match command {
        Some(command) if !command.trim().is_empty() && !title.contains(command) => command,
        _ => title,
    }
}

fn command_of(fields: &ToolCallUpdateFields) -> Option<&str> {
    fields.raw_input.as_ref()?.get("command")?.as_str()
}

fn description_of(fields: &ToolCallUpdateFields) -> Option<&str> {
    fields.raw_input.as_ref()?.get("description")?.as_str()
}

/// Asking, and the questions standing while nobody has answered them.
///
/// This is the one surface with state, because several questions can stand at
/// once and an answer has to carry the identifier it was asked with.
pub struct ConsentAsk<P: Present> {
    present: Arc<P>,
    standing: Mutex<Vec<Standing>>,
    /// The questions Turn View listed last, so each is asked once however
    /// often the list is shown, and withdrawn when it leaves the list.
    listed: Mutex<Vec<RequestId>>,
    emit: Mutex<Option<Emit<Action>>>,
}

/// A question that is up, and the options it was asked with.
///
/// The options are kept so that an answer can be checked against what was
/// actually offered before it leaves. That check is also made by the turn,
/// which holds the same options; making it here as well means a surface
/// cannot be the place a choice is invented.
struct Standing {
    id: RequestId,
    options: Vec<PermissionOptionId>,
}

impl<P: Present> ConsentAsk<P> {
    pub fn new(present: Arc<P>) -> Self {
        Self {
            present,
            standing: Mutex::new(Vec::new()),
            listed: Mutex::new(Vec::new()),
            emit: Mutex::new(None),
        }
    }

    /// The questions still up, in the order they were asked.
    pub fn standing(&self) -> Vec<RequestId> {
        self.standing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|s| s.id.clone())
            .collect()
    }

    /// A person chose `option` for the question `id`.
    ///
    /// Called by whatever the card is wired to — a click, a key, a tap. Four
    /// things are refused here, and each of them would otherwise be a way to
    /// manufacture an answer nobody gave:
    ///
    /// - an identifier that is not standing, because the question it names is
    ///   already answered or already withdrawn;
    /// - an option the request did not offer, because a person can only
    ///   choose from what they were shown;
    /// - anything at all, if nobody is listening yet;
    /// - and, by omission, silence: see [`Self::dismissed`].
    pub fn chose(&self, id: &RequestId, option: &PermissionOptionId) {
        let (emit, offered) = {
            let mut standing = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(index) = standing.iter().position(|s| s.id == *id) else {
                // Not standing: answered already, or withdrawn while the
                // click was in flight. The identifier's answer is whatever it
                // already has.
                return;
            };
            if !standing[index].options.iter().any(|o| o == option) {
                // A choice that was never offered is not an answer. Leaving
                // the question standing is deliberate: it was not answered,
                // so it is still being asked.
                return;
            }
            let removed = standing.remove(index);
            let emit = self
                .emit
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            (emit, removed)
        };

        // The question comes down before the answer goes out, so that a
        // report which re-enters cannot find it still standing.
        self.present.withdraw(&offered.id);

        if let Some(emit) = emit {
            // Every lock is released: a report must not re-enter this card
            // through a lock the report could reach.
            emit(Action::Choose(offered.id, option.clone()));
        }
    }

    /// A person closed the question without choosing.
    ///
    /// Reported as a dismissal, never as a choice; Turn View answers it
    /// `Cancelled`. The question comes off the screen because there is
    /// nothing on screen to answer.
    pub fn dismissed(&self, id: &RequestId) {
        let emit = {
            let mut standing = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
            let was = standing.len();
            standing.retain(|s| s.id != *id);
            (standing.len() != was).then(|| {
                self.emit
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            })
        };
        self.present.withdraw(id);
        if let Some(Some(emit)) = emit {
            emit(Action::Dismiss(id.clone()));
        }
    }

    /// Somewhere to report what a person did.
    pub fn start(&self, emit: Emit<Action>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }

    /// Put up a question `session` asks, offering exactly the options it
    /// carried.
    pub fn ask(&self, id: RequestId, session: &SessionId, request: &RequestPermissionRequest) {
        let options: Vec<PermissionOptionId> = request
            .options
            .iter()
            .map(|option| option.option_id.clone())
            .collect();

        let shown = id.clone();
        self.standing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Standing {
                id,
                options: options.clone(),
            });

        // Outside the lock: rendering may take as long as it likes, and it
        // must not hold up a withdrawal arriving on another thread.
        self.present.ask(&shown, session, request, &options);
    }

    /// The question no longer has anyone to answer it: take it down.
    pub fn withdraw(&self, id: &RequestId) {
        self.standing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|s| s.id != *id);
        self.present.withdraw(id);
    }
}

/// Reports what is standing and whether anyone is listening, which is the
/// whole of this surface's state.
impl<P: Present> fmt::Debug for ConsentAsk<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConsentAsk")
            .field("standing", &self.standing())
            .field(
                "listening",
                &self
                    .emit
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_some(),
            )
            .finish_non_exhaustive()
    }
}

/// Turn View's `QuestionScreen`: the consent card, asked each question new
/// to the list and told to withdraw each that left it.
impl<P: Present> QuestionScreen for ConsentAsk<P> {
    fn start(&self, emit: Emit<Action>) {
        Self::start(self, emit);
    }

    fn show(&self, questions: Vec<Question>) {
        let (new, gone) = {
            let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
            let gone: Vec<RequestId> = listed
                .iter()
                .filter(|id| !questions.iter().any(|question| question.id == **id))
                .cloned()
                .collect();
            let new: Vec<Question> = questions
                .into_iter()
                .filter(|question| !listed.contains(&question.id))
                .collect();
            listed.retain(|id| !gone.contains(id));
            listed.extend(new.iter().map(|question| question.id.clone()));
            (new, gone)
        };
        // No lock held: the card may report back from inside a call.
        for question in new {
            self.ask(question.id, &question.session, &question.request);
        }
        for id in &gone {
            self.withdraw(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card that renders nothing and remembers everything.
    #[derive(Default)]
    struct Rendered {
        asked: Mutex<Vec<(RequestId, Vec<PermissionOptionId>)>>,
        sessions: Mutex<Vec<SessionId>>,
        withdrawn: Mutex<Vec<RequestId>>,
    }

    impl Present for Rendered {
        fn ask(
            &self,
            id: &RequestId,
            session: &SessionId,
            _request: &RequestPermissionRequest,
            options: &[PermissionOptionId],
        ) {
            self.sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(session.clone());
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((id.clone(), options.to_vec()));
        }
        fn withdraw(&self, id: &RequestId) {
            self.withdrawn
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(id.clone());
        }
    }

    impl Rendered {
        fn asked(&self) -> Vec<(RequestId, Vec<PermissionOptionId>)> {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
        fn withdrawn(&self) -> Vec<RequestId> {
            self.withdrawn
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    fn asking() -> (Arc<Rendered>, ConsentAsk<Rendered>, Arc<Mutex<Vec<Action>>>) {
        let present = Arc::new(Rendered::default());
        let consent = ConsentAsk::new(Arc::clone(&present));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&heard);
        consent.start(Arc::new(move |a: Action| {
            sink.lock().unwrap_or_else(PoisonError::into_inner).push(a);
        }));
        (present, consent, heard)
    }

    /// The choices reported, each with the question it answers.
    fn answers(heard: &Arc<Mutex<Vec<Action>>>) -> Vec<(RequestId, PermissionOptionId)> {
        heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|action| match action {
                Action::Choose(id, option) => Some((id.clone(), option.clone())),
                Action::Dismiss(_) => None,
            })
            .collect()
    }

    #[test]
    fn consent_a_dismissal_comes_down_and_is_reported_as_no_answer() {
        let (present, consent, heard) = asking();
        let id = crate::fixtures::request("one");
        consent.ask(
            id.clone(),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        consent.dismissed(&id);

        assert!(answers(&heard).is_empty(), "a dismissal answered");
        assert_eq!(
            *heard.lock().unwrap_or_else(PoisonError::into_inner),
            vec![Action::Dismiss(id.clone())]
        );
        assert_eq!(present.withdrawn(), vec![id]);
    }

    fn question(n: i64, session: &str) -> Question {
        let mut request = crate::fixtures::permission();
        request.session_id = SessionId::new(session);
        Question {
            id: RequestId::Number(n),
            session: SessionId::new(session),
            request: Arc::from(request),
        }
    }

    #[test]
    fn consent_a_question_is_asked_once_and_withdrawn_when_it_leaves_the_list() {
        let (present, consent, _) = asking();

        QuestionScreen::show(&consent, vec![question(1, "s1")]);
        QuestionScreen::show(&consent, vec![question(1, "s1")]);
        QuestionScreen::show(&consent, Vec::new());

        let asked: Vec<RequestId> = present.asked().into_iter().map(|(id, _)| id).collect();
        assert_eq!(
            asked,
            vec![RequestId::Number(1)],
            "asked twice, or not at all"
        );
        assert_eq!(present.withdrawn(), vec![RequestId::Number(1)]);
    }

    #[test]
    fn consent_the_card_is_told_the_session_that_asks() {
        let (present, consent, _) = asking();

        QuestionScreen::show(&consent, vec![question(1, "s1"), question(2, "s2")]);

        assert_eq!(
            *present
                .sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            vec![SessionId::new("s1"), SessionId::new("s2")]
        );
        assert_eq!(
            card_of("s2", &crate::fixtures::permission(), &[])
                .session
                .as_deref(),
            Some("s2")
        );
    }

    #[test]
    fn a_question_is_offered_exactly_the_options_it_carried() {
        let (present, consent, _) = asking();
        consent.ask(
            crate::fixtures::request("one"),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        let asked = present.asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            asked[0].1,
            vec![
                PermissionOptionId::new("allow"),
                PermissionOptionId::new("reject")
            ]
        );
    }

    #[test]
    fn an_answer_carries_the_identifier_it_was_asked_with() {
        let (_, consent, heard) = asking();
        consent.ask(
            crate::fixtures::request("one"),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );
        consent.ask(
            crate::fixtures::request("two"),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        consent.chose(
            &crate::fixtures::request("two"),
            &PermissionOptionId::new("allow"),
        );

        let heard = answers(&heard);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].0, crate::fixtures::request("two"));
        assert_eq!(consent.standing(), vec![crate::fixtures::request("one")]);
    }

    #[test]
    fn an_option_that_was_never_offered_is_not_an_answer() {
        let (_, consent, heard) = asking();
        let id = crate::fixtures::request("one");
        consent.ask(
            id.clone(),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        consent.chose(&id, &PermissionOptionId::new("something_nobody_was_shown"));

        assert!(answers(&heard).is_empty());
        // Still being asked, because it was not answered.
        assert_eq!(consent.standing(), vec![id]);
    }

    #[test]
    fn a_question_that_is_not_standing_cannot_be_answered_twice() {
        let (_, consent, heard) = asking();
        let id = crate::fixtures::request("one");
        consent.ask(
            id.clone(),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        consent.chose(&id, &PermissionOptionId::new("allow"));
        consent.chose(&id, &PermissionOptionId::new("reject"));

        assert_eq!(
            answers(&heard).len(),
            1,
            "the second choice was not an answer"
        );
    }

    #[test]
    fn a_withdrawn_question_comes_down_and_answers_nothing() {
        let (present, consent, heard) = asking();
        let id = crate::fixtures::request("one");
        consent.ask(
            id.clone(),
            &SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        consent.withdraw(&id);

        assert!(consent.standing().is_empty());
        assert_eq!(present.withdrawn(), vec![id.clone()]);
        assert!(answers(&heard).is_empty());
        // And it cannot be answered afterwards.
        consent.chose(&id, &PermissionOptionId::new("allow"));
        assert!(answers(&heard).is_empty());
    }

    use crate::fixtures::{permission_offering, permission_to_run};
    use agent_client_protocol_schema::v1::{PermissionOption, PermissionOptionKind};

    fn ids(request: &RequestPermissionRequest) -> Vec<PermissionOptionId> {
        request
            .options
            .iter()
            .map(|option| option.option_id.clone())
            .collect()
    }

    fn card(request: &RequestPermissionRequest) -> Card {
        card_of("s1", request, &ids(request))
    }

    /// "No answer nobody gave", on a card: every option, in its order, none added.
    #[test]
    fn every_option_the_request_carried_is_offered_in_its_order() {
        let request = permission_offering(vec![
            PermissionOption::new("a", "Allow once", PermissionOptionKind::AllowOnce),
            PermissionOption::new("b", "Allow always", PermissionOptionKind::AllowAlways),
            PermissionOption::new("c", "Reject once", PermissionOptionKind::RejectOnce),
            PermissionOption::new("d", "Reject always", PermissionOptionKind::RejectAlways),
        ]);
        let labels: Vec<_> = card(&request)
            .choices
            .into_iter()
            .map(|choice| choice.label)
            .collect();
        assert_eq!(
            labels,
            ["Allow once", "Allow always", "Reject once", "Reject always"],
            "the count and the order are the agent's"
        );
    }

    #[test]
    fn the_option_id_is_the_requests_own() {
        let request = crate::fixtures::permission();
        let choices = card(&request).choices;
        assert_eq!(choices[0].id, "allow");
        assert_eq!(choices[1].id, "reject");
    }

    /// The card adds no decline of its own.
    #[test]
    fn a_request_with_no_way_to_decline_gains_none_here() {
        let request = permission_offering(vec![PermissionOption::new(
            "allow",
            "Allow",
            PermissionOptionKind::AllowOnce,
        )]);
        assert_eq!(card(&request).choices.len(), 1, "a choice was manufactured");
    }

    #[test]
    fn an_option_with_no_label_is_still_something_to_click() {
        let request = crate::fixtures::permission();
        let unknown = PermissionOptionId::from("a-choice-the-request-did-not-describe");
        let card = card_of("s1", &request, &[unknown]);
        assert_eq!(
            card.choices[0].label,
            "a-choice-the-request-did-not-describe"
        );
    }

    /// The label is prose an agent wrote. An agent that spelled "Reject" as
    /// "Allow" would otherwise get it drawn as the safe-looking button.
    #[test]
    fn the_primary_is_the_first_way_to_allow_by_kind_never_by_label() {
        let request = permission_offering(vec![
            PermissionOption::new("no", "Allow", PermissionOptionKind::RejectOnce),
            PermissionOption::new("always", "Keep going", PermissionOptionKind::AllowAlways),
            PermissionOption::new("once", "Once", PermissionOptionKind::AllowOnce),
        ]);
        let primaries: Vec<_> = card(&request)
            .choices
            .into_iter()
            .map(|choice| choice.primary)
            .collect();
        assert_eq!(primaries, [false, true, false]);
    }

    #[test]
    fn a_request_with_no_way_to_allow_has_no_primary() {
        let request = permission_offering(vec![
            PermissionOption::new("no", "No", PermissionOptionKind::RejectOnce),
            PermissionOption::new("never", "Never", PermissionOptionKind::RejectAlways),
        ]);
        assert!(card(&request).choices.iter().all(|choice| !choice.primary));
    }

    #[test]
    fn an_option_the_request_did_not_describe_is_never_the_primary() {
        let request = crate::fixtures::permission();
        let unknown = PermissionOptionId::from("undescribed");
        let card = card_of(
            "s1",
            &request,
            &[unknown, PermissionOptionId::from("allow")],
        );
        assert_eq!(
            card.choices.iter().map(|c| c.primary).collect::<Vec<_>>(),
            [false, true]
        );
    }

    /// An agent's title arrives shortened, cut where it chose. The command
    /// the call will actually run is in its input, whole.
    #[test]
    fn the_command_is_the_calls_own_input_when_the_title_cut_it() {
        let command = "screencapture -l $(lsappinfo info -only bundleID Alacritty) out.png \
                       2>/dev/null || screencapture -x out.png";
        let request = permission_to_run("shell · screencapture -l $(lsappinfo…", command, None);
        assert_eq!(card(&request).subject, Subject::Command(command.to_owned()));
    }

    #[test]
    fn the_command_is_never_shortened() {
        let command = format!("echo {}", "x".repeat(5_000));
        let request = permission_to_run("Run a command", &command, None);
        assert_eq!(card(&request).subject.text().len(), command.len());
    }

    #[test]
    fn a_title_that_already_holds_the_command_is_the_subject() {
        let request = permission_to_run("`rm -rf build/`", "rm -rf build/", None);
        assert_eq!(
            card(&request).subject,
            Subject::Command("`rm -rf build/`".to_owned())
        );
    }

    /// A request with nothing to say is drawn with nothing, rather than with
    /// a sentence this file made up about it.
    #[test]
    fn a_request_that_says_nothing_is_drawn_with_nothing_invented() {
        let request = crate::fixtures::permission();
        assert_eq!(card(&request).subject, Subject::Command(String::new()));
        assert_eq!(card(&request).explanation, None);
    }

    #[test]
    fn an_explanation_is_the_agents_own_description() {
        let request = permission_to_run(
            "rm -rf build/",
            "rm -rf build/",
            Some("Clears the build output"),
        );
        assert_eq!(
            card(&request).explanation.as_deref(),
            Some("Clears the build output")
        );
    }

    /// An agent-shaped empty string would open a gap the card has nothing to
    /// put in.
    #[test]
    fn whitespace_is_not_an_explanation() {
        assert_eq!(explanation(Some("  \n\t ")), None);
        assert_eq!(explanation(None), None);
        let request = permission_to_run("ls", "ls", Some("   "));
        assert_eq!(card(&request).explanation, None);
    }

    #[test]
    fn escape_declines_with_the_first_reject_once() {
        let request = permission_offering(vec![
            PermissionOption::new("yes", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("never", "Never", PermissionOptionKind::RejectAlways),
            PermissionOption::new("no", "No", PermissionOptionKind::RejectOnce),
        ]);
        assert_eq!(card(&request).declines.as_deref(), Some("no"));
    }

    #[test]
    fn escape_falls_back_to_reject_always() {
        let request = permission_offering(vec![
            PermissionOption::new("yes", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("never", "Never", PermissionOptionKind::RejectAlways),
        ]);
        assert_eq!(card(&request).declines.as_deref(), Some("never"));
    }

    /// No key picks an answer when nothing offered says no.
    #[test]
    fn consent_escape_answers_nothing_when_nothing_declines() {
        let request = permission_offering(vec![
            PermissionOption::new("once", "Allow once", PermissionOptionKind::AllowOnce),
            PermissionOption::new("always", "Allow always", PermissionOptionKind::AllowAlways),
        ]);
        assert_eq!(card(&request).declines, None);
    }

    #[test]
    fn a_label_that_says_reject_is_not_a_way_to_decline() {
        let request = permission_offering(vec![PermissionOption::new(
            "go",
            "Reject",
            PermissionOptionKind::AllowOnce,
        )]);
        assert_eq!(card(&request).declines, None);
    }
}
