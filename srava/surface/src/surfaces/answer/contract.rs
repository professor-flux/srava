//! What the answer card is told and what it may say, typed on both sides;
//! `app/src/bindings.ts` is generated from these.

use crate::screens::answer::screen::{self, Screen, ToolLine};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::bridge::newest::Said;
use crate::bridge::page::Told;

/// What the answer card is told to draw.
///
/// `Screen` is `screens`' and has no serialisation of its own —
/// deliberately, since a type that could be serialised is a type something
/// will send. The translation happens here, at the edge, once. The whole
/// screen crosses on every render, under the question it answers.
///
/// No `Debug`: it carries the agent's text, as `ConsentCard` does.
#[derive(Clone, Serialize, Type)]
pub(crate) struct AnswerScreen {
    heading: Option<String>,
    /// Which prompt's reply is on the card (`Answering::reply`): a redraw
    /// of the same reply keeps the reader's place, and another starts at
    /// the top. `null` when the traffic belongs to no prompt.
    reply: Option<u64>,
    face: Face,
    /// The word for what the agent is doing while it works
    /// (`Screen::working`), drawn beside a spinner; `null` once its reply
    /// streams. The card draws no tool lines.
    working: Option<String>,
    /// Which draw this is, counted from 1 per run: the page keeps only a
    /// newer one.
    #[specta(type = specta_typescript::Number)]
    drawn: u64,
}

/// `screen::Face`, in the tagged shape the answer card switches on.
///
/// `kind` uses the same lowercase words `View`'s tag used, so the page's
/// switch keeps its case labels. No `Debug`, as `AnswerScreen`.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Face {
    Nothing,
    /// A reply still being written, as much of it as has arrived. The
    /// answer card keeps a reader's place across redraws of the same `id`.
    /// It also crosses as the blocks it is becoming, so it is drawn in the
    /// shapes it will finish in.
    Streaming {
        id: String,
        text: String,
        blocks: Vec<Block>,
    },
    /// A reply that has finished, as the shapes the answer card draws.
    Finished {
        blocks: Vec<Block>,
    },
    Message {
        text: String,
    },
    Plain {
        text: String,
    },
}

/// One tool call's line, in the shape the conversation draws it. No
/// `Debug`: its title is the agent's.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Tool {
    id: String,
    title: String,
    /// The word `screens::answer::view::badge` decided for this line's kind;
    /// `None` draws no badge. The page never picks this word itself.
    badge: Option<String>,
    // Not optional on the wire: `ToolLine::status` is not optional either —
    // a line only exists once it has one (see `screen::merge_tool`).
    status: String,
}

/// One block of a finished reply, in the answer card's own vocabulary.
///
/// `markdown::Block` is `screens`' and has no serialisation of its
/// own, for the same reason `View` has none: a type that can be serialised
/// is a type something will send. The translation happens here, at the
/// edge, once. No `Debug`, as `AnswerScreen`.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(tag = "block", rename_all = "camelCase")]
pub(crate) enum Block {
    Para {
        spans: Vec<Span>,
    },
    Heading {
        spans: Vec<Span>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Span>>,
    },
    /// `copy`, here and on `Table`, is what a copy of the block takes
    /// (`markdown::copy`): `null` when the block is only read, and while a
    /// reply streams, since a block still being written is not the one a
    /// person would paste.
    Code {
        text: String,
        copy: Option<String>,
    },
    Note {
        spans: Vec<Span>,
    },
    Table {
        header: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        copy: Option<String>,
    },
}

/// A run of a block's text, as `markdown::spans` read it. Every variant is
/// text the page sets as text; a link's URL is shown, never followed.
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(tag = "span", rename_all = "camelCase")]
pub(crate) enum Span {
    Text { text: String },
    Strong { text: String },
    Emph { text: String },
    Code { text: String },
    Link { text: String, url: String },
}

impl From<crate::screens::answer::markdown::Span> for Span {
    fn from(span: crate::screens::answer::markdown::Span) -> Self {
        use crate::screens::answer::markdown::Span;
        match span {
            Span::Text(text) => Self::Text { text },
            Span::Strong(text) => Self::Strong { text },
            Span::Emph(text) => Self::Emph { text },
            Span::Code(text) => Self::Code { text },
            Span::Link { text, url } => Self::Link { text, url },
        }
    }
}

/// One string of a reply, as the spans the page draws.
fn spans(text: &str) -> Vec<Span> {
    crate::screens::answer::markdown::spans(text)
        .into_iter()
        .map(Span::from)
        .collect()
}

impl Block {
    /// One block, copyable only once the reply it belongs to has finished.
    pub(crate) fn of(block: crate::screens::answer::markdown::Block, finished: bool) -> Self {
        use crate::screens::answer::markdown::{Block, copy};
        let row = |cells: Vec<String>| cells.iter().map(|c| spans(c)).collect();
        let copy = finished.then(|| copy(&block)).flatten();
        match block {
            Block::Para(text) => Self::Para {
                spans: spans(&text),
            },
            Block::Heading(text) => Self::Heading {
                spans: spans(&text),
            },
            Block::List { ordered, items } => Self::List {
                ordered,
                items: items.iter().map(|i| spans(i)).collect(),
            },
            // A fence is kept exactly as sent: `**` in code is code.
            Block::Code(text) => Self::Code { text, copy },
            Block::Note(text) => Self::Note {
                spans: spans(&text),
            },
            Block::Table { header, rows } => Self::Table {
                header: row(header),
                rows: rows.into_iter().map(row).collect(),
                copy,
            },
        }
    }
}

impl AnswerScreen {
    pub(crate) fn of(
        heading: Option<&str>,
        reply: Option<crate::screens::answer::ReplyId>,
        screen: &Screen,
        drawn: u64,
    ) -> Self {
        Self {
            heading: heading.map(str::to_owned),
            reply: reply.map(crate::screens::answer::ReplyId::as_u64),
            face: wire_face(&screen.face),
            working: screen.working().map(str::to_owned),
            drawn,
        }
    }
}

/// `screen::Face`, as the tagged shape the answer card switches on.
fn wire_face(face: &screen::Face) -> Face {
    match face {
        screen::Face::Nothing => Face::Nothing,
        screen::Face::Streaming { id, text } => Face::Streaming {
            id: id.clone(),
            text: text.clone(),
            blocks: crate::screens::answer::markdown::parse_partial(text)
                .into_iter()
                .map(|block| Block::of(block, false))
                .collect(),
        },
        screen::Face::Finished { blocks } => Face::Finished {
            blocks: blocks
                .iter()
                .cloned()
                .map(|block| Block::of(block, true))
                .collect(),
        },
        screen::Face::Message { text } => Face::Message { text: text.clone() },
        screen::Face::Plain { text } => Face::Plain { text: text.clone() },
    }
}

/// One `ToolLine`, in the shape the conversation draws it.
pub(crate) fn wire_tool(line: &ToolLine) -> Tool {
    Tool {
        id: line.id.clone(),
        title: line.title.clone(),
        badge: line
            .kind
            .and_then(crate::screens::answer::view::badge)
            .map(str::to_owned),
        status: tool_status_word(line.status),
    }
}

/// `View::ToolCallState`, as the single lowercase word the answer card switches on.
fn tool_status_word(status: crate::screens::answer::view::ToolCallState) -> String {
    use crate::screens::answer::view::ToolCallState;
    match status {
        ToolCallState::Pending => "pending",
        ToolCallState::InProgress => "in_progress",
        ToolCallState::Completed => "completed",
        ToolCallState::Failed => "failed",
    }
    .to_owned()
}

/// Everything the answer card can be told.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum AnswerTold {
    /// The whole screen, under the question it answers.
    Screen(AnswerScreen),
    /// The person's own field is open, holding this text: a written gesture
    /// opened it, or Prompt Builder shows it holding other text than the
    /// page last reported.
    OpenField(String),
    /// The field closed.
    CloseField,
}

impl Told for AnswerTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Screen(_) => "screen",
            Self::OpenField(_) => "openField",
            Self::CloseField => "closeField",
        }
    }
    fn undoes(&self) -> Option<&'static str> {
        matches!(self, Self::CloseField).then_some("openField")
    }
}

/// Everything the answer card may say. Its `Debug` names only the kind:
/// `Typed` and `Sent` hold a person's words.
#[derive(Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum AnswerSaid {
    Ready,
    Measured {
        #[specta(type = specta_typescript::Number)]
        width: f64,
        #[specta(type = specta_typescript::Number)]
        height: f64,
    },
    /// The field's whole contents, never the newest character.
    Typed {
        text: String,
    },
    /// Enter in the field: the field as sent, so the final never depends on
    /// the last `Typed` having arrived first.
    Sent {
        text: String,
    },
    /// Escape in the field: not an empty utterance, and not a dismissal.
    GaveUp,
    /// The card was closed. Not an answer.
    Dismissed,
    /// The card's expand: read its reply in its conversation, in the
    /// sessions panel, instead of here.
    Expanded,
}

impl core::fmt::Debug for AnswerSaid {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "AnswerSaid::{}", self.kind())
    }
}

impl Said for AnswerSaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Measured { .. } => "measured",
            Self::Typed { .. } => "typed",
            Self::Sent { .. } => "sent",
            Self::GaveUp => "gaveUp",
            Self::Dismissed => "dismissed",
            Self::Expanded => "expanded",
        }
    }
    fn latest_wins(&self) -> bool {
        matches!(self, Self::Measured { .. } | Self::Typed { .. })
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for AnswerSaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        use crate::table::Screen;
        match self {
            Self::Ready | Self::Measured { .. } | Self::Dismissed | Self::Expanded => None,
            Self::Typed { .. } | Self::Sent { .. } | Self::GaveUp => Some(Screen::Typing),
        }
    }
}
/// What the answer command reaches.
pub(crate) struct Wired {
    pub(crate) present: std::sync::Arc<super::AnswerPresent>,
    pub(crate) typing: std::sync::Arc<super::typing::TypingField>,
    /// What the card is drawing, and where its conversation is read.
    pub(crate) turns: std::sync::Arc<crate::TurnCards>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Everything the answer card says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn answer(
    webview: tauri::Webview,
    seq: u64,
    said: AnswerSaid,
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
    if !crate::table::belongs(&said, crate::table::Window::Answer) {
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
        AnswerSaid::Ready => wired.present.resend(),
        AnswerSaid::Measured { width, height } => wired.present.measured(width, height),
        AnswerSaid::Typed { text } => wired.typing.typed(&text),
        AnswerSaid::Sent { text } => wired.typing.sent(&text),
        AnswerSaid::GaveUp => wired.typing.gave_up(),
        AnswerSaid::Dismissed => {
            // Silence is not an answer, and there is no question
            // here to be silent about. A person is done looking — or,
            // with the field open, done asking.
            super::close_answer(&wired.present, &wired.typing, Some(wired.present.closing()));
        }
        AnswerSaid::Expanded => {
            // The conversation comes out first, so the card goes as the
            // panel arrives; a reply with no conversation leaves the card
            // where it is.
            if wired.turns.expand() {
                super::close_answer(&wired.present, &wired.typing, Some(wired.present.closing()));
            }
        }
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
            (AnswerSaid::Ready, None),
            (
                AnswerSaid::Measured {
                    width: 1.0,
                    height: 1.0,
                },
                None,
            ),
            (
                AnswerSaid::Typed {
                    text: "a".to_owned(),
                },
                Some(Screen::Typing),
            ),
            (
                AnswerSaid::Sent {
                    text: "a".to_owned(),
                },
                Some(Screen::Typing),
            ),
            (AnswerSaid::GaveUp, Some(Screen::Typing)),
            (AnswerSaid::Dismissed, None),
            (AnswerSaid::Expanded, None),
        ];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Answer, "{}", said.kind());
            }
        }
    }

    use crate::screens::answer::screen::Face;

    use super::*;
    use crate::bridge::newest::Newest;

    fn typed(text: &str) -> AnswerSaid {
        AnswerSaid::Typed {
            text: text.to_owned(),
        }
    }

    /// The name a log line carries is the name the page posts under.
    #[test]
    fn a_message_names_itself_as_the_page_spells_it() {
        let message = serde_json::from_value::<AnswerSaid>(
            serde_json::json!({"kind": "typed", "text": "a person's words"}),
        )
        .expect("the shape the page posts");
        assert_eq!(message.kind(), "typed");
    }

    /// A question sent carries the field as sent, and is a thing a person
    /// did: taken however it arrives, never dropped as overtaken.
    #[test]
    fn a_sent_question_carries_its_words_and_always_counts() {
        let message = serde_json::from_value::<AnswerSaid>(
            serde_json::json!({"kind": "sent", "text": "what is this"}),
        )
        .expect("the shape the page posts");
        let AnswerSaid::Sent { text } = &message else {
            panic!("Enter in the field is a send");
        };
        assert_eq!(text, "what is this");

        let mut newest = Newest::default();
        assert!(newest.fresh('a', 9, &typed("what is this")));
        assert!(newest.fresh('a', 1, &message));
        assert!(newest.fresh('a', 1, &message));
    }

    #[test]
    fn a_dismissal_carries_nothing_because_it_answers_nothing() {
        let message: AnswerSaid =
            serde_json::from_str(r#"{"kind":"dismissed"}"#).expect("the shape the page posts");
        assert!(matches!(message, AnswerSaid::Dismissed));
    }

    /// The tag the answer page switches on, spelled the way its `case` labels are.
    #[test]
    fn the_answer_card_is_told_a_kind_it_has_a_case_for() {
        let json = serde_json::to_value(AnswerScreen::of(None, None, &Screen::default(), 0))
            .expect("serialisable");
        assert_eq!(json["face"]["kind"], "nothing");

        let mut screen = Screen::default();
        screen.face = Face::Message {
            text: "Done.".to_owned(),
        };
        let json =
            serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("serialisable");
        assert_eq!(json["face"]["kind"], "message");
        assert_eq!(json["face"]["text"], "Done.");
    }

    /// Told in the envelope the page's `receive` switches on: the kind as
    /// its tag, a screen as its value, and nothing else beside a field's
    /// opening or closing.
    #[test]
    fn the_answer_card_is_told_in_its_envelope() {
        let screen = serde_json::to_value(AnswerTold::Screen(AnswerScreen::of(
            None,
            None,
            &Screen::default(),
            0,
        )))
        .expect("serialisable");
        assert_eq!(screen["kind"], "screen");
        assert_eq!(screen["value"]["face"]["kind"], "nothing");

        let open =
            serde_json::to_value(AnswerTold::OpenField("why".to_owned())).expect("serialisable");
        assert_eq!(
            open,
            serde_json::json!({"kind": "openField", "value": "why"})
        );
        let close = serde_json::to_value(AnswerTold::CloseField).expect("serialisable");
        assert_eq!(close, serde_json::json!({"kind": "closeField"}));
    }

    /// The reply crosses as the number the page compares, so a finished
    /// reply is known for the one it was streaming.
    #[test]
    fn an_answer_crosses_naming_its_reply() {
        let prompt = crate::screens::answer::ReplyId::new(7);
        let json =
            serde_json::to_value(AnswerScreen::of(None, Some(prompt), &Screen::default(), 0))
                .expect("serialisable");
        assert_eq!(json["reply"], prompt.as_u64());
    }

    /// The draw counter crosses as the number the page compares, so a
    /// redraw arriving late can be told from a newer one already drawn.
    #[test]
    fn a_screen_crosses_with_which_draw_it_is() {
        let json = serde_json::to_value(AnswerScreen::of(None, None, &Screen::default(), 42))
            .expect("serialisable");
        assert_eq!(json["drawn"], 42);
    }

    #[test]
    fn an_answer_crosses_under_its_question() {
        let json = serde_json::to_value(AnswerScreen::of(
            Some("what is this"),
            None,
            &Screen::default(),
            0,
        ))
        .expect("serialisable");
        assert_eq!(json["heading"], "what is this");
        assert_eq!(json["face"]["kind"], "nothing");
    }

    /// Across the wire, an unnamed kind is still a message with text in
    /// it, not an empty object.
    #[test]
    fn something_with_no_rendering_crosses_as_the_text_it_is() {
        let mut screen = Screen::default();
        screen.face = Face::Plain {
            text: "a kind this build cannot name".to_owned(),
        };
        let json =
            serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("serialisable");
        assert_eq!(json["face"]["kind"], "plain");
        assert_eq!(json["face"]["text"], "a kind this build cannot name");
    }

    /// The exact wire shape the answer page switches on: `face.kind: "finished"`,
    /// and each block tagged `block` with its own vocabulary — the answer page's
    /// `case` labels are single words, so a rename on either side that still
    /// compiles is exactly what this test exists to catch.
    #[test]
    fn a_finished_reply_carries_its_blocks() {
        let mut screen = Screen::default();
        screen.face = Face::Finished {
            blocks: vec![crate::screens::answer::markdown::Block::Heading(
                "Findings".to_owned(),
            )],
        };
        let json = serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("a value");
        assert_eq!(json["face"]["kind"], "finished");
        assert_eq!(json["face"]["blocks"][0]["block"], "heading");
        assert_eq!(json["face"]["blocks"][0]["spans"][0]["span"], "text");
        assert_eq!(json["face"]["blocks"][0]["spans"][0]["text"], "Findings");
    }

    /// The full shape, one of every kind, matched against the exact JSON
    /// the answer page is written to switch on.
    #[test]
    fn a_finished_reply_serialises_to_the_documented_shape() {
        use crate::screens::answer::markdown::Block;

        let mut screen = Screen::default();
        screen.face = Face::Finished {
            blocks: vec![
                Block::Heading("h".to_owned()),
                Block::Para("p **s** *e* `c` [l](u)".to_owned()),
                Block::List {
                    ordered: true,
                    items: vec!["i".to_owned()],
                },
                Block::Code("**c**".to_owned()),
                Block::Note("n".to_owned()),
                Block::Table {
                    header: vec![String::new(), "h".to_owned()],
                    rows: vec![vec!["r".to_owned()]],
                },
            ],
        };
        let json = serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("a value");
        let expected = serde_json::json!({
            "heading": null,
            "reply": null,
            "face": {
                "kind": "finished",
                "blocks": [
                    {"block": "heading", "spans": [{"span": "text", "text": "h"}]},
                    {"block": "para", "spans": [
                        {"span": "text", "text": "p "},
                        {"span": "strong", "text": "s"},
                        {"span": "text", "text": " "},
                        {"span": "emph", "text": "e"},
                        {"span": "text", "text": " "},
                        {"span": "code", "text": "c"},
                        {"span": "text", "text": " "},
                        {"span": "link", "text": "l", "url": "u"},
                    ]},
                    {"block": "list", "ordered": true, "items": [[{"span": "text", "text": "i"}]]},
                    {"block": "code", "text": "**c**", "copy": "**c**"},
                    {"block": "note", "spans": [{"span": "text", "text": "n"}]},
                    {"block": "table",
                     "header": [[], [{"span": "text", "text": "h"}]],
                     "rows": [[[{"span": "text", "text": "r"}]]],
                     "copy": null},
                ]
            },
            "working": null,
            "drawn": 0,
        });
        assert_eq!(json, expected);
    }

    /// A block is offered for copying once its reply has finished, never
    /// while it is still being written.
    #[test]
    fn a_block_is_copyable_only_once_its_reply_has_finished() {
        let reply = "```\nrev(s)\n```\n| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |";
        let mut screen = Screen::default();
        screen.face = Face::Streaming {
            id: "m1".to_owned(),
            text: reply.to_owned(),
        };
        let json = serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("a value");
        assert_eq!(json["face"]["blocks"][0]["block"], "code");
        assert_eq!(json["face"]["blocks"][0]["copy"], serde_json::Value::Null);
        assert_eq!(json["face"]["blocks"][1]["copy"], serde_json::Value::Null);

        screen.face = Face::Finished {
            blocks: crate::screens::answer::markdown::parse(reply),
        };
        let json = serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("a value");
        assert_eq!(json["face"]["blocks"][0]["copy"], "rev(s)");
        assert_eq!(json["face"]["blocks"][1]["copy"], "a\tb\n1\t2\n3\t4");
    }

    /// The exact wire shape the conversation is written to switch on for a
    /// tool call: the id it keys its one line by, and the tool's own
    /// badge/status as the single lowercase words its rendering compares
    /// against. A rename on either side that still compiles must fail here
    /// rather than silently drawing nothing.
    #[test]
    fn a_tool_call_serialises_to_the_documented_shape() {
        use crate::screens::answer::view::{ToolCallKind, ToolCallState};

        let line = ToolLine {
            id: "tc-1".to_owned(),
            title: "Read run log tail".to_owned(),
            kind: Some(ToolCallKind::Execute),
            status: ToolCallState::InProgress,
        };
        let json = serde_json::to_value(wire_tool(&line)).expect("a value");
        let expected = serde_json::json!({
            "id": "tc-1",
            "title": "Read run log tail",
            "badge": "run",
            "status": "in_progress",
        });
        assert_eq!(json, expected);
    }

    /// A `ToolLine` with no kind crosses the wire as `badge: null`, never
    /// a guessed one — `ToolLine::kind` is itself an `Option` for exactly
    /// this reason (see `screen::merge_tool`).
    #[test]
    fn a_tool_line_with_no_kind_crosses_as_null_not_a_guess() {
        use crate::screens::answer::view::ToolCallState;

        let line = ToolLine {
            id: "tc-1".to_owned(),
            title: "Read run log tail".to_owned(),
            kind: None,
            status: ToolCallState::Completed,
        };
        let json = serde_json::to_value(wire_tool(&line)).expect("a value");
        assert_eq!(json["id"], "tc-1");
        assert_eq!(json["badge"], serde_json::Value::Null);
        assert_eq!(json["status"], "completed");
    }

    /// A screen crosses as one message with the word for what the agent is
    /// doing beside its face, and no tool lines — the shape the answer page
    /// reads.
    #[test]
    fn a_screen_crosses_as_one_message_with_its_word_beside_its_face() {
        use crate::screens::answer::screen::{Doing, Face, Screen, ToolLine};
        use crate::screens::answer::view::{ToolCallKind, ToolCallState};

        let mut screen = Screen::default();
        screen.face = Face::Streaming {
            id: "m1".to_owned(),
            text: "hello".to_owned(),
        };
        screen.tools = vec![ToolLine {
            id: "tc-1".to_owned(),
            title: "Read the log".to_owned(),
            kind: Some(ToolCallKind::Read),
            status: ToolCallState::InProgress,
        }];
        screen.doing = Some(Doing::Calling("tc-1".to_owned()));

        let json =
            serde_json::to_value(AnswerScreen::of(None, None, &screen, 0)).expect("serialisable");
        assert_eq!(json["face"]["kind"], "streaming");
        assert_eq!(json["face"]["text"], "hello");
        assert_eq!(json["face"]["blocks"][0]["block"], "para");
        assert_eq!(json["face"]["blocks"][0]["spans"][0]["text"], "hello");
        assert_eq!(json["working"], "Reading");
        assert!(json.get("tools").is_none(), "the card draws no tool lines");
    }
}
