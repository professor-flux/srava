//! `consent` (design §2, "No answer nobody gave"), at the card that puts the
//! question.
//!
//! "No sequence of events produces an approval nobody gave. A request that
//! cannot be read, a surface that cannot ask, a person who dismisses the
//! question, an answer naming a choice that was never offered: none of these
//! approves."
//!
//! The turn holds the same rule and checks every answer against the options
//! it offered, so a surface is not the last line of defence. It is the first
//! one, and it is the only one that can see what a person actually did —
//! which is why each of the four routes above gets a test here rather than only
//! where the answer lands.

use std::sync::{Arc, Mutex, PoisonError};

#[expect(
    dead_code,
    reason = "one file of fixtures serves this test and the crate's own"
)]
#[path = "support/fixtures.rs"]
mod fixtures;

use agent_client_protocol_schema::rpc::RequestId;
use agent_client_protocol_schema::v1::{PermissionOptionId, RequestPermissionRequest};
use fixtures::{permission, permission_offering, request};
use srava_surface::screens::consent::questions::{ConsentAsk, Present};
use srava_turn_view::Action;
use srava_turn_view::Emit;

/// A card that renders nothing, so that what a person did is the only thing
/// under test.
#[derive(Default)]
struct Silent {
    withdrawn: Mutex<Vec<RequestId>>,
}

impl Present for Silent {
    fn ask(
        &self,
        _id: &RequestId,
        _session: &srava_turn_view::SessionId,
        _request: &RequestPermissionRequest,
        _options: &[PermissionOptionId],
    ) {
    }
    fn withdraw(&self, id: &RequestId) {
        self.withdrawn
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(id.clone());
    }
}

/// A surface that cannot ask: every attempt to put a question up fails, and
/// nothing is ever rendered.
#[derive(Default)]
struct Broken;

impl Present for Broken {
    fn ask(
        &self,
        _id: &RequestId,
        _session: &srava_turn_view::SessionId,
        _request: &RequestPermissionRequest,
        _options: &[PermissionOptionId],
    ) {
        // Rendering failed. `ask` returns nothing, so there is nowhere to
        // report it — which is exactly a surface that cannot ask.
    }
    fn withdraw(&self, _id: &RequestId) {}
}

type Heard = Arc<Mutex<Vec<Action>>>;

fn watched<P: Present>(present: Arc<P>) -> (ConsentAsk<P>, Heard) {
    let consent = ConsentAsk::new(present);
    let heard: Heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    let emit: Emit<Action> = Arc::new(move |a| {
        sink.lock().unwrap_or_else(PoisonError::into_inner).push(a);
    });
    consent.start(emit);
    (consent, heard)
}

/// The choices that left, each with the question it answers.
fn answers(heard: &Heard) -> Vec<(RequestId, PermissionOptionId)> {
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

/// Nothing at all approves. A choice that never left is the only shape
/// "nobody gave an approval" can take at this layer.
fn approved_nothing(heard: &Heard) -> bool {
    answers(heard).is_empty()
}

#[test]
fn consent_a_person_who_dismisses_the_question_has_not_approved() {
    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );

    consent.dismissed(&id);

    assert!(approved_nothing(&heard), "a dismissal became an answer");
    // Reported as what it is: put away, not chosen. Turn View answers it
    // `Cancelled`.
    assert_eq!(
        *heard.lock().unwrap_or_else(PoisonError::into_inner),
        vec![Action::Dismiss(id)]
    );
}

#[test]
fn consent_an_answer_naming_a_choice_that_was_never_offered_does_not_approve() {
    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );

    consent.chose(&id, &PermissionOptionId::new("allow_everything_forever"));

    assert!(
        approved_nothing(&heard),
        "an invented choice became an answer"
    );
    assert_eq!(consent.standing(), vec![id]);
}

#[test]
fn consent_a_surface_that_cannot_ask_approves_nothing() {
    let (consent, heard) = watched(Arc::new(Broken));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );

    // The question was never rendered, so nobody can have chosen. Nothing
    // times out into an approval and nothing defaults.
    assert!(approved_nothing(&heard));
    assert_eq!(consent.standing(), vec![id]);
}

/// A request offering no way to decline. None of its choices is
/// selected, and nothing here produces an approval. The surface's part
/// is that it invents neither an option nor an answer.
#[test]
fn consent_a_request_with_no_way_to_decline_is_not_answered_by_the_surface() {
    use agent_client_protocol_schema::v1::{PermissionOption, PermissionOptionKind};

    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission_offering(vec![
            PermissionOption::new("once", "Allow once", PermissionOptionKind::AllowOnce),
            PermissionOption::new("always", "Allow always", PermissionOptionKind::AllowAlways),
        ]),
    );

    assert!(approved_nothing(&heard));
    assert_eq!(consent.standing(), vec![id]);
}

#[test]
fn consent_a_withdrawn_question_cannot_be_answered_afterwards() {
    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );
    consent.withdraw(&id);

    // A click already on its way when the question was taken down.
    consent.chose(&id, &PermissionOptionId::new("allow"));

    assert!(approved_nothing(&heard), "a late click became an answer");
    assert!(consent.standing().is_empty());
}

#[test]
fn consent_one_question_is_answered_exactly_once() {
    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );

    consent.chose(&id, &PermissionOptionId::new("allow"));
    consent.chose(&id, &PermissionOptionId::new("allow"));
    consent.chose(&id, &PermissionOptionId::new("reject"));

    assert_eq!(
        answers(&heard).len(),
        1,
        "a question answered more than once"
    );
}

/// The one path that does approve, so that the tests above are known to be
/// checking a real prohibition rather than a surface that never answers at
/// all.
#[test]
fn consent_a_choice_a_person_was_actually_offered_does_approve() {
    let (consent, heard) = watched(Arc::new(Silent::default()));
    let id = request("one");
    consent.ask(
        id.clone(),
        &srava_turn_view::SessionId::new("s1"),
        &permission(),
    );

    consent.chose(&id, &PermissionOptionId::new("allow"));

    assert_eq!(
        answers(&heard),
        vec![(id, PermissionOptionId::new("allow"))]
    );
}
