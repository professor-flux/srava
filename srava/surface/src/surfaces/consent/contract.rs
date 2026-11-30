//! What the consent card is told and what it may say, typed on both sides;
//! `app/src/bindings.ts` is generated from these.
//!
//! Nothing here decides anything. A message says what a person did; what it
//! means is `screens`'.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::bridge::newest::Said;
use crate::bridge::page::Told;

/// What the consent card is told to draw.
///
/// No `Debug`: the subject is agent-authored.
#[derive(Clone, Serialize, Type)]
pub(crate) struct ConsentCard {
    /// Whom the card's answer goes to, flattened beside the rest: the page
    /// posts by this tag and never by whether an id is present, because a
    /// JSON-RPC id may itself be `null`.
    #[serde(flatten)]
    answers: Answers,
    /// Which send this is (`screens::consent::stack::Draw`): the page echoes
    /// it back with `drawn` and with whatever it posts for a click, so the
    /// host can check a click against the report for this exact card.
    draw: u64,
    /// The session that asks, as a person calls it: the words its latest
    /// prompt asked. `None` on srava's own grant cards.
    session: Option<String>,
    heading: String,
    subject: Subject,
    explanation: Option<String>,
    choices: Vec<Offered>,
    /// The option Escape answers with, which the page presses rather than
    /// choosing one; `None` and Escape does nothing.
    declines: Option<String>,
}

/// Whom a consent card's answer goes to, and so which message the page posts.
///
/// Closed, so that an agent's question without its id, or srava's own card
/// with one, cannot be built. Crosses as `answers: "agent"` with the id beside
/// it, or `answers: "srava"` with the grant beside it.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "answers", rename_all = "camelCase")]
pub(crate) enum Answers {
    /// The agent's question: the page posts `chose`, with the id in its own
    /// JSON-RPC shape — a number stays a number, and `null` stays `null`.
    Agent { id: RequestIdDto },
    /// srava's own grant card: the page posts `grant`, echoing which grant,
    /// and reaches no agent.
    Srava { grant: GrantDto },
}

/// `screens::consent::grants::Grant`, in the spelling the page carries and
/// echoes back.
///
/// Closed both ways: a grant the page names that is not one of these fails
/// to deserialise rather than taking down some other card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum GrantDto {
    Capture,
    Chord,
}

impl From<crate::screens::consent::grants::Grant> for GrantDto {
    fn from(grant: crate::screens::consent::grants::Grant) -> Self {
        use crate::screens::consent::grants::Grant;
        match grant {
            Grant::Capture => Self::Capture,
            Grant::Chord => Self::Chord,
        }
    }
}

impl From<GrantDto> for crate::screens::consent::grants::Grant {
    fn from(grant: GrantDto) -> Self {
        match grant {
            GrantDto::Capture => Self::Capture,
            GrantDto::Chord => Self::Chord,
        }
    }
}

#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Subject {
    Command { text: String },
    Permission { text: String },
}

#[derive(Clone, Serialize, Type)]
pub(crate) struct Offered {
    id: String,
    label: String,
    primary: bool,
}

impl ConsentCard {
    pub(crate) fn of(
        card: &crate::screens::consent::Card,
        answers: Answers,
        draw: crate::screens::consent::stack::Draw,
    ) -> Self {
        use crate::screens::consent::Subject as Asked;
        Self {
            answers,
            draw: draw.number(),
            session: card.session.clone(),
            heading: card.subject.heading().to_owned(),
            subject: match &card.subject {
                Asked::Command(text) => Subject::Command { text: text.clone() },
                Asked::Permission(text) => Subject::Permission { text: text.clone() },
            },
            explanation: card.explanation.clone(),
            choices: card
                .choices
                .iter()
                .map(|choice| Offered {
                    id: choice.id.clone(),
                    label: choice.label.clone(),
                    primary: choice.primary,
                })
                .collect(),
            declines: card.declines.clone(),
        }
    }
}

/// A JSON-RPC request id exactly as it came: a number stays a number, a
/// string a string, `null` null. The protocol's own `RequestId` has no
/// `specta::Type`, so this is its shape at the edge.
///
/// Not a string: a JSON-RPC id may be a number, and one that went out as `5`
/// and came back as `"5"` is a different id, so the answer would match
/// nothing standing and the question could never be answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(untagged)]
pub(crate) enum RequestIdDto {
    // Untagged, a unit variant is `null` on the wire; specta would name it
    // by its identifier, so its payload is said to be `()` — `null` in
    // TypeScript too.
    #[specta(type = ())]
    Null,
    Number(i64),
    Str(String),
}

impl From<agent_client_protocol_schema::rpc::RequestId> for RequestIdDto {
    fn from(id: agent_client_protocol_schema::rpc::RequestId) -> Self {
        use agent_client_protocol_schema::rpc::RequestId;
        match id {
            RequestId::Null => Self::Null,
            RequestId::Number(n) => Self::Number(n),
            RequestId::Str(s) => Self::Str(s),
        }
    }
}

impl From<RequestIdDto> for agent_client_protocol_schema::rpc::RequestId {
    fn from(id: RequestIdDto) -> Self {
        match id {
            RequestIdDto::Null => Self::Null,
            RequestIdDto::Number(n) => Self::Number(n),
            RequestIdDto::Str(s) => Self::Str(s),
        }
    }
}

/// Everything the consent card can be told.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum ConsentTold {
    Card(ConsentCard),
}

impl Told for ConsentTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Card(_) => "card",
        }
    }
}

/// Everything the consent card may say. Its `Debug` names only the kind:
/// the identifiers it echoes are the agent's.
#[derive(Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum ConsentSaid {
    Ready,
    /// A card was drawn: which send it was, and so when it could first have
    /// been seen — a press naming it must come after by
    /// `screens::consent::stack::ARMING`.
    Drawn {
        draw: u64,
    },
    Measured {
        #[specta(type = specta_typescript::Number)]
        width: f64,
        #[specta(type = specta_typescript::Number)]
        height: f64,
    },
    /// An option was pressed; every identifier exactly as it was drawn,
    /// including which send the card was.
    Chose {
        draw: u64,
        id: RequestIdDto,
        option: String,
    },
    /// A grant card was answered, echoing which grant and which send.
    Grant {
        draw: u64,
        grant: GrantDto,
        option: String,
    },
}

impl core::fmt::Debug for ConsentSaid {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ConsentSaid::{}", self.kind())
    }
}

impl Said for ConsentSaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Drawn { .. } => "drawn",
            Self::Measured { .. } => "measured",
            Self::Chose { .. } => "chose",
            Self::Grant { .. } => "grant",
        }
    }
    fn latest_wins(&self) -> bool {
        matches!(self, Self::Measured { .. } | Self::Drawn { .. })
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for ConsentSaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        use crate::table::Screen;
        match self {
            Self::Ready | Self::Drawn { .. } | Self::Measured { .. } => None,
            Self::Chose { .. } => Some(Screen::Questions),
            Self::Grant { .. } => Some(Screen::Permission),
        }
    }
}
/// What the consent command reaches.
pub(crate) struct Wired {
    pub(crate) present: std::sync::Arc<super::ConsentPresent>,
    pub(crate) ask:
        std::sync::Arc<crate::screens::consent::questions::ConsentAsk<super::ConsentPresent>>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Whether a post is a press that came before its card could have been
/// seen, and is refused (`screens::consent::stack::ARMING`).
pub(crate) const fn too_soon(said: &ConsentSaid, armed: bool) -> bool {
    matches!(said, ConsentSaid::Chose { .. } | ConsentSaid::Grant { .. }) && !armed
}

/// Everything the consent card says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn consent(
    webview: tauri::Webview,
    seq: u64,
    said: ConsentSaid,
    wired: tauri::State<'_, Wired>,
) {
    if !super::SPEC.speaks(webview.label()) {
        tracing::warn!(
            from = webview.label(),
            kind = said.kind(),
            "a window posted something that is not its to say"
        );
        return;
    }
    if !crate::table::belongs(&said, crate::table::Window::Consent) {
        tracing::warn!(
            kind = said.kind(),
            "a page sent a message for a screen its window does not show"
        );
        return;
    }
    let fresh = wired
        .newest
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .fresh(super::SPEC.label, seq, &said);
    if !fresh {
        tracing::debug!(
            seq,
            kind = said.kind(),
            "a post overtaken by a later one of its kind was dropped"
        );
        return;
    }
    match said {
        // Anything sent while the page was loading reached nothing, so it is
        // sent again — to it, and to no other window.
        ConsentSaid::Ready => wired.present.resend(),
        ConsentSaid::Drawn { draw } => wired.present.drawn(draw.into()),
        // Too soon after the card it names was drawn to have been meant for
        // it — the second press of a double-click, a held key, or a click
        // naming the card before this one.
        ConsentSaid::Chose { draw, .. } | ConsentSaid::Grant { draw, .. }
            if too_soon(&said, wired.present.armed(draw.into())) =>
        {
            wired.present.too_soon();
        }
        // The identifiers cross untouched — the request's id in its own
        // JSON-RPC shape, a number staying a number. `chose` refuses an
        // option the request did not offer.
        ConsentSaid::Chose { id, option, .. } => wired.ask.chose(&id.into(), &option.into()),
        ConsentSaid::Grant { grant, option, .. } => wired.present.granted(grant.into(), &option),
        ConsentSaid::Measured { width, height } => wired.present.measured(width, height),
    }
}

#[cfg(test)]
mod tests {
    /// Every message this window's page can send reaches only a screen this
    /// window shows (`surface/docs/design.md` §2, Each screen shown once).
    #[test]
    fn mounted_a_windows_messages_reach_only_its_screens() {
        use crate::table::{Mounted as _, Screen, Window, window};
        let all = [
            (ConsentSaid::Ready, None),
            (ConsentSaid::Drawn { draw: 1 }, None),
            (
                ConsentSaid::Measured {
                    width: 1.0,
                    height: 1.0,
                },
                None,
            ),
            (
                ConsentSaid::Chose {
                    draw: 1,
                    id: RequestIdDto::Number(1),
                    option: "allow".to_owned(),
                },
                Some(Screen::Questions),
            ),
            (
                ConsentSaid::Grant {
                    draw: 1,
                    grant: GrantDto::Capture,
                    option: "open".to_owned(),
                },
                Some(Screen::Permission),
            ),
        ];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Consent, "{}", said.kind());
            }
        }
    }

    use super::*;

    /// The command refuses a choice or a grant before the card is armed, and
    /// lets everything else through.
    #[test]
    fn armed_the_command_refuses_an_early_choice_or_grant() {
        let chose = ConsentSaid::Chose {
            draw: 1,
            id: RequestIdDto::Number(1),
            option: "allow".to_owned(),
        };
        let grant = ConsentSaid::Grant {
            draw: 1,
            grant: GrantDto::Capture,
            option: "open".to_owned(),
        };
        assert!(too_soon(&chose, false));
        assert!(too_soon(&grant, false));
        assert!(!too_soon(&chose, true));
        assert!(!too_soon(&grant, true));
        for other in [
            ConsentSaid::Ready,
            ConsentSaid::Drawn { draw: 1 },
            ConsentSaid::Measured {
                width: 1.0,
                height: 1.0,
            },
        ] {
            assert!(!too_soon(&other, false));
        }
    }

    /// The card, in the spelling the consent page draws.
    #[test]
    fn a_consent_card_crosses_in_the_shape_consent_js_draws() {
        use crate::screens::consent::{Card, Offered, Subject};

        let card = Card {
            session: Some("s2".to_owned()),
            subject: Subject::Command("rm -rf build/".to_owned()),
            explanation: Some("Clears the build output".to_owned()),
            choices: vec![
                Offered {
                    id: "allow".to_owned(),
                    label: "Allow".to_owned(),
                    primary: true,
                },
                Offered {
                    id: "reject".to_owned(),
                    label: "Reject".to_owned(),
                    primary: false,
                },
            ],
            declines: Some("reject".to_owned()),
        };
        let id = agent_client_protocol_schema::rpc::RequestId::Str("r1".to_owned());
        let json = serde_json::to_value(ConsentCard::of(
            &card,
            Answers::Agent { id: id.into() },
            crate::screens::consent::stack::Draw::from(7),
        ))
        .expect("serialisable");
        assert_eq!(
            json,
            serde_json::json!({
                "answers": "agent",
                "draw": 7,
                "id": "r1",
                "session": "s2",
                "heading": "Srava needs permission",
                "subject": {"kind": "command", "text": "rm -rf build/"},
                "explanation": "Clears the build output",
                "choices": [
                    {"id": "allow", "label": "Allow", "primary": true},
                    {"id": "reject", "label": "Reject", "primary": false},
                ],
                "declines": "reject",
            })
        );
    }

    /// Told in the envelope the page's `receive` switches on: `card` as the
    /// tag, the card as its value.
    #[test]
    fn the_consent_card_is_told_in_its_envelope() {
        use crate::screens::consent::{Card, Offered, Subject};

        let card = Card {
            session: None,
            subject: Subject::Command("ls".to_owned()),
            explanation: None,
            choices: vec![Offered {
                id: "allow".to_owned(),
                label: "Allow".to_owned(),
                primary: true,
            }],
            declines: None,
        };
        let id = agent_client_protocol_schema::rpc::RequestId::Number(5);
        let told = serde_json::to_value(ConsentTold::Card(ConsentCard::of(
            &card,
            Answers::Agent { id: id.into() },
            crate::screens::consent::stack::Draw::from(1),
        )))
        .expect("serialisable");
        assert_eq!(told["kind"], "card");
        assert_eq!(told["value"]["id"], 5);
        assert_eq!(told["value"]["subject"]["text"], "ls");
    }

    /// What the consent page sends back for a click on a card drawn with `id`: the
    /// id exactly as the page received it, and the option, as the command
    /// takes it.
    fn echoed(id: &agent_client_protocol_schema::rpc::RequestId) -> ConsentSaid {
        use crate::screens::consent::{Card, Offered, Subject};

        let card = Card {
            session: None,
            subject: Subject::Command("ls".to_owned()),
            explanation: None,
            choices: vec![Offered {
                id: "allow".to_owned(),
                label: "Allow".to_owned(),
                primary: true,
            }],
            declines: None,
        };
        let drawn = serde_json::to_value(ConsentCard::of(
            &card,
            Answers::Agent {
                id: id.clone().into(),
            },
            crate::screens::consent::stack::Draw::from(1),
        ))
        .expect("serialisable");
        let posted = serde_json::json!({
            "kind": "chose",
            "draw": drawn["draw"],
            "id": drawn["id"],
            "option": "allow",
        });
        serde_json::from_value::<ConsentSaid>(posted).expect("the shape the page posts")
    }

    /// A numeric JSON-RPC id goes out as a number and comes back as the same
    /// number. Stringified on the way, it would come back as `"5"` — another
    /// id, matching nothing standing.
    #[test]
    fn a_numeric_request_id_comes_back_as_the_number_it_went_out_as() {
        use agent_client_protocol_schema::rpc::RequestId;

        let id = RequestId::Number(5);
        let ConsentSaid::Chose { id: back, .. } = echoed(&id) else {
            panic!("a click is a choice");
        };
        assert_eq!(RequestId::from(back), id);
    }

    #[test]
    fn a_string_request_id_comes_back_as_the_string_it_went_out_as() {
        use agent_client_protocol_schema::rpc::RequestId;

        let id = RequestId::Str("5".to_owned());
        let ConsentSaid::Chose { id: back, .. } = echoed(&id) else {
            panic!("a click is a choice");
        };
        assert_eq!(RequestId::from(back), id);
    }

    /// End to end: a question asked under a numeric id, drawn, clicked and
    /// read back, is answered — and the stringified id the host used to
    /// rebuild would not have been.
    #[test]
    fn a_click_on_a_question_with_a_numeric_id_answers_it() {
        use std::sync::{Arc, Mutex, PoisonError};

        use crate::screens::consent::questions::{ConsentAsk, Present};
        use agent_client_protocol_schema::rpc::RequestId;
        use agent_client_protocol_schema::v1::{PermissionOptionId, RequestPermissionRequest};
        use srava_turn_view::Action;

        struct Nowhere;
        impl Present for Nowhere {
            fn ask(
                &self,
                _: &RequestId,
                _: &srava_turn_view::SessionId,
                _: &RequestPermissionRequest,
                _: &[PermissionOptionId],
            ) {
            }
            fn withdraw(&self, _: &RequestId) {}
        }

        let ask = ConsentAsk::new(Arc::new(Nowhere));
        let heard = Arc::new(Mutex::new(Vec::<Action>::new()));
        let sink = Arc::clone(&heard);
        ask.start(Arc::new(move |a: Action| {
            sink.lock().unwrap_or_else(PoisonError::into_inner).push(a);
        }));
        let id = RequestId::Number(5);
        ask.ask(
            id.clone(),
            &srava_turn_view::SessionId::new("s1"),
            &crate::fixtures::permission(),
        );

        ask.chose(
            &RequestId::Str("5".to_owned()),
            &PermissionOptionId::new("allow"),
        );
        assert!(
            heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty(),
            "\"5\" is not the id 5"
        );

        let ConsentSaid::Chose {
            id: back, option, ..
        } = echoed(&id)
        else {
            panic!("a click is a choice");
        };
        ask.chose(&back.into(), &option.into());

        let heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(heard.len(), 1, "the question was not answered");
        assert!(matches!(&heard[0], Action::Choose(answered, _) if *answered == id));
        assert!(ask.standing().is_empty());
    }

    /// A grant card answers no question, so it is tagged srava's and carries
    /// no id at all — the tag, not the missing id, is how the page knows to
    /// post `grant` rather than `chose`.
    #[test]
    fn a_grant_card_is_tagged_as_sravas_and_carries_no_question_id() {
        let grant = crate::screens::consent::grants::Grant::Capture;
        let card = crate::screens::consent::grants::grant_card(grant);
        let json = serde_json::to_value(ConsentCard::of(
            &card,
            Answers::Srava {
                grant: grant.into(),
            },
            crate::screens::consent::stack::Draw::from(1),
        ))
        .expect("serialisable");
        assert_eq!(json["answers"], "srava");
        assert_eq!(json["draw"], 1);
        assert_eq!(json["grant"], "capture");
        assert!(json.get("id").is_none(), "a grant card has no id to carry");
        assert_eq!(json["subject"]["kind"], "permission");
        assert_eq!(
            json["heading"],
            crate::screens::consent::Subject::Permission(String::new()).heading()
        );
    }

    /// A JSON-RPC id may be `null`. An agent's question asked under it is
    /// still the agent's, so it crosses tagged `agent` with its `null` id —
    /// and a page that told the two apart by the id would draw it as a grant
    /// card and answer it as one.
    #[test]
    fn an_agents_question_with_a_null_id_is_still_tagged_as_the_agents() {
        use agent_client_protocol_schema::rpc::RequestId;

        let card = crate::screens::consent::grants::grant_card(
            crate::screens::consent::grants::Grant::Capture,
        );
        let json = serde_json::to_value(ConsentCard::of(
            &card,
            Answers::Agent {
                id: RequestId::Null.into(),
            },
            crate::screens::consent::stack::Draw::from(1),
        ))
        .expect("serialisable");
        assert_eq!(json["answers"], "agent");
        assert_eq!(json.get("id"), Some(&serde_json::Value::Null));

        let ConsentSaid::Chose { id: back, .. } = echoed(&RequestId::Null) else {
            panic!("a click on the agent's question is a choice");
        };
        assert_eq!(RequestId::from(back), RequestId::Null);
    }

    #[test]
    fn a_grant_answer_arrives_as_its_grant_and_option() {
        let message: ConsentSaid =
            serde_json::from_str(r#"{"kind":"grant","draw":1,"grant":"chord","option":"open"}"#)
                .expect("the shape");
        assert!(matches!(
            message,
            ConsentSaid::Grant { grant: GrantDto::Chord, option, .. } if option == "open"
        ));
    }

    /// Each grant goes out named and comes back as the same grant, through
    /// the shape the consent page echoes.
    #[test]
    fn each_grant_comes_back_as_the_grant_it_went_out_as() {
        use crate::screens::consent::grants::{Grant, grant_card};

        for grant in [Grant::Capture, Grant::Chord] {
            let drawn = serde_json::to_value(ConsentCard::of(
                &grant_card(grant),
                Answers::Srava {
                    grant: grant.into(),
                },
                crate::screens::consent::stack::Draw::from(1),
            ))
            .expect("serialisable");
            let posted = serde_json::json!({
                "kind": "grant",
                "draw": drawn["draw"],
                "grant": drawn["grant"],
                "option": "later",
            });
            let ConsentSaid::Grant {
                grant: back,
                option,
                ..
            } = serde_json::from_value::<ConsentSaid>(posted).expect("the shape the page posts")
            else {
                panic!("an answer to a grant card is a grant");
            };
            assert_eq!(Grant::from(back), grant);
            assert_eq!(option, "later");
        }
    }

    /// A grant the page names that srava does not know takes nothing down.
    #[test]
    fn an_unknown_grant_fails_rather_than_being_guessed() {
        assert!(
            serde_json::from_str::<ConsentSaid>(
                r#"{"kind":"grant","draw":1,"grant":"camera","option":"open"}"#
            )
            .is_err()
        );
    }

    /// Both dimensions: a card's width is checked, not assumed.
    #[test]
    fn a_measurement_carries_both_dimensions() {
        let message: ConsentSaid =
            serde_json::from_str(r#"{"kind":"measured","width":420,"height":212.5}"#)
                .expect("the shape");
        let ConsentSaid::Measured { width, height } = message else {
            panic!("a measurement");
        };
        assert_eq!(width.to_bits(), 420f64.to_bits());
        assert_eq!(height.to_bits(), 212.5f64.to_bits());
    }

    /// What the command is handed: the message, as the value the page passed.
    #[test]
    fn a_posted_message_is_read_as_the_message() {
        let message = serde_json::from_value::<ConsentSaid>(
            serde_json::json!({"kind": "chose", "draw": 1, "id": "req-1", "option": "allow"}),
        )
        .expect("the shape that arrives");
        let ConsentSaid::Chose { id, option, .. } = message else {
            panic!("a click is a choice");
        };
        assert_eq!(
            agent_client_protocol_schema::rpc::RequestId::from(id),
            agent_client_protocol_schema::rpc::RequestId::Str("req-1".to_owned())
        );
        assert_eq!(option, "allow");
    }

    /// When the consent card drew, in the shape the consent page posts it —
    /// naming which send it was.
    #[test]
    fn a_card_saying_it_was_drawn_is_read() {
        assert!(matches!(
            serde_json::from_value::<ConsentSaid>(serde_json::json!({"kind": "drawn", "draw": 3}))
                .expect("the shape the page posts"),
            ConsentSaid::Drawn { draw: 3 }
        ));
    }

    /// The handshake the host needs, in the shape the page sends it.
    #[test]
    fn a_surface_saying_it_is_listening_is_read() {
        assert!(matches!(
            serde_json::from_value::<ConsentSaid>(serde_json::json!({"kind": "ready"}))
                .expect("the handshake"),
            ConsentSaid::Ready
        ));
    }

    /// The exact JSON the consent page posts when a person clicks an option.
    #[test]
    fn a_choice_arrives_as_the_two_identifiers_it_was_drawn_with() {
        let message: ConsentSaid =
            serde_json::from_str(r#"{"kind":"chose","draw":1,"id":"req-1","option":"allow-once"}"#)
                .expect("the shape the page posts");
        let ConsentSaid::Chose { id, option, .. } = message else {
            panic!("a click is a choice");
        };
        assert_eq!(
            agent_client_protocol_schema::rpc::RequestId::from(id),
            agent_client_protocol_schema::rpc::RequestId::Str("req-1".to_owned())
        );
        assert_eq!(option, "allow-once", "the option id is never mapped");
    }

    /// Field names are the contract with the page. A rename on either side
    /// must fail here rather than quietly reporting nothing.
    #[test]
    fn an_unknown_kind_fails_rather_than_being_ignored() {
        assert!(serde_json::from_str::<ConsentSaid>(r#"{"kind":"clicked"}"#).is_err());
    }
}
