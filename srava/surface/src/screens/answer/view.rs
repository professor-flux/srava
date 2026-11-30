//! What the answer card is asked to draw, as a value rather than as markup.
//!
//! One step sits between [`Told`] and the HTML: a total function from what
//! the core says to what a person sees. It exists so that "nothing is dropped" is checkable
//! without a screen — a rendering rule expressed only in JavaScript is a rule
//! nothing in this repository can test.
//!
//! The rule it carries is that **every input produces a view**. There is no
//! path through here that returns nothing, and the tests hold that down by
//! exhausting the variants rather than by sampling them.

use std::fmt;

use crate::screens::answer::Told;
use crate::screens::answer::event::AgentEvent;
use crate::screens::answer::wording;
use agent_client_protocol_schema::v1::{
    ContentBlock, ContentChunk, SessionUpdate, ToolCallStatus, ToolKind,
};

/// What the answer card shows. Each variant is a shape the design draws.
///
/// `Debug` is written by hand: every variant carries a person's words or an
/// agent's, and those never reach a log. It names the variant and says how
/// much text it holds.
#[derive(Clone, PartialEq, Eq)]
pub enum View {
    /// Something with a rendering of its own.
    Message { text: String },
    /// A piece of a message the agent is still writing.
    ///
    /// Carries the id of the message it belongs to, because that is what
    /// makes a chunk a chunk: everything sharing an id is one message being
    /// written, and a change of id starts another. The answer card appends by
    /// that id rather than replacing, which is the difference between
    /// reading a reply and watching one word flicker.
    Streaming { id: String, text: String },
    /// The agent's own reasoning, streamed the same way.
    ///
    /// Kept apart from `Streaming` because it is not the answer, and a
    /// person reading it should be able to tell.
    Thinking { id: String, text: String },
    /// A kind this build has no particular rendering for, shown as what it is
    /// rather than dropped or guessed at.
    Plain { text: String },
    /// Session bookkeeping: a title, a token count, a list of commands.
    ///
    /// It reaches a surface, so nothing is dropped, but not the answer card's face. A
    /// person asked a question and is reading the answer; a session title
    /// arriving twelve seconds later and taking the reply's place is a
    /// drop, committed against the thing they actually wanted.
    /// The surface writes these to its log instead — still shown, still
    /// nothing invented, and no longer in the way.
    Housekeeping { text: String },
    /// A reply whose turn has ended, parsed as a whole.
    ///
    /// Structure appears only here, because only here is the reply complete.
    /// While it is still being written it is `Streaming`, and plain.
    Finished {
        blocks: Vec<crate::screens::answer::markdown::Block>,
    },
    /// A tool call, at whichever point in its life this update describes.
    ///
    /// `tool_call_id` is the identity the answer card updates by: the
    /// protocol's initial `ToolCall` and every later `ToolCallUpdate` for the
    /// same call share it, and that is what turns 33 updates for 7 calls into 7
    /// lines rather than 33.
    ///
    /// `title`, `kind` and `status` are each `Option` because a
    /// `ToolCallUpdate`'s fields are all optional — a field left `None` means
    /// "unchanged", not "blank" — and `view_of`/`from_update` are stateless:
    /// neither holds a table of tool calls seen so far, so a `None` here cannot
    /// be resolved to the original value. It is passed on as `None` and it is
    /// the answer card, which does keep that state, that keeps whatever it last
    /// displayed for this id instead of overwriting it with nothing.
    ToolCall {
        id: String,
        title: Option<String>,
        kind: Option<ToolCallKind>,
        status: Option<ToolCallState>,
    },
    /// Nothing to show. The card's face is empty.
    Nothing,
}

impl fmt::Debug for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let chars = |text: &str| text.chars().count();
        match self {
            Self::Message { text } => write!(f, "Message({} chars)", chars(text)),
            Self::Streaming { id, text } => write!(f, "Streaming({id}, {} chars)", chars(text)),
            Self::Thinking { id, text } => write!(f, "Thinking({id}, {} chars)", chars(text)),
            Self::Plain { text } => write!(f, "Plain({} chars)", chars(text)),
            Self::Housekeeping { text } => write!(f, "Housekeeping({} chars)", chars(text)),
            Self::Finished { blocks } => f.debug_tuple("Finished").field(blocks).finish(),
            Self::ToolCall {
                id, kind, status, ..
            } => f
                .debug_struct("ToolCall")
                .field("id", id)
                .field("kind", kind)
                .field("status", status)
                .finish_non_exhaustive(),
            Self::Nothing => f.write_str("Nothing"),
        }
    }
}

/// The tool call's category, in the answer card's own words rather than the
/// protocol's `Debug` syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Execute,
    Think,
    Fetch,
    SwitchMode,
    Other,
}

/// Where a tool call is in its life, in the answer card's own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallState {
    Pending,
    InProgress,
    Completed,
    Failed,
}

/// What the answer card draws for something the core showed.
///
/// Total by construction: every variant of `Told` leaves with a `View`, and
/// no arm returns nothing. That is what "nothing is dropped" asks of a surface, made structural
/// so it cannot be broken by an arm somebody forgot to add — `Told` is not
/// `#[non_exhaustive]`, so a new variant fails to compile here rather than
/// falling through to silence.
pub fn view_of(shown: &Told) -> View {
    match shown {
        Told::FromAgent(_, event) => from_agent(event),
        Told::Superseded(_) => View::Message {
            // Without this a cancelled answer and a slow one look identical.
            text: wording::SUPERSEDED.to_owned(),
        },
        Told::AgentGone => View::Message {
            text: wording::AGENT_GONE.to_owned(),
        },
        // The person was already told the question was replaced, at the
        // moment it happened. This is the later fact that the agent has
        // stopped talking about it, and a second message saying the same
        // thing would take the place of whatever is standing now — the very
        // displacement bookkeeping must never cause. It reaches a surface as
        // bookkeeping, which is a surface: nothing is dropped.
        Told::Abandoned(_) => View::Housekeeping {
            text: "a superseded turn ended".to_owned(),
        },
        // The reply's text is the answer card's: it accumulated the chunks.
        // What arrives here is the fact that the turn ended, so the blocks are
        // empty and the answer card fills them from what it already holds.
        Told::TurnFinished(_) => View::Finished { blocks: Vec::new() },
    }
}

/// A message from the agent.
///
/// A kind the schema itself could not name arrives as text and is shown as
/// text. Nothing here tries to interpret it: a guess at how to render an
/// unknown thing is a way of showing something that was never sent. The
/// conversation beside the sessions list reads each thing said by it too.
pub(crate) fn from_agent(event: &AgentEvent) -> View {
    match event {
        AgentEvent::Named(update) => from_update(update),
        AgentEvent::Unnamed(raw) => View::Plain {
            text: raw.as_str().to_owned(),
        },
        // Said about the session rather than about anything a person
        // asked. Told, but not on the answer card's face.
        AgentEvent::Bookkeeping(raw) => View::Housekeeping {
            text: raw.as_str().to_owned(),
        },
    }
}

/// The text inside a named update, where this build knows how to find it.
///
/// A kind with no arm here still reaches a person — `Plain`, so nothing is dropped
/// — but `{:?}` on a protocol struct is Rust syntax, not prose. It shows a
/// reader `AgentMessageChunk { content: Text(TextContent { text: "..." }) }`
/// where the sentence should be, which is the same as not rendering it. The
/// arms below are the kinds a conversation is actually made of.
pub(crate) fn from_update(update: &SessionUpdate) -> View {
    match update {
        // What the agent is saying, as it says it.
        SessionUpdate::AgentMessageChunk(chunk) => match text_of(&chunk.content) {
            Some(text) => View::Streaming {
                id: chunk_id(chunk, "message"),
                text,
            },
            None => plainly(update),
        },
        // Its reasoning, which is not the answer and is marked apart.
        SessionUpdate::AgentThoughtChunk(chunk) => match text_of(&chunk.content) {
            Some(text) => View::Thinking {
                id: chunk_id(chunk, "thought"),
                text,
            },
            None => plainly(update),
        },
        // Bookkeeping the agent keeps about the session rather than
        // anything a person asked for. Named individually rather than
        // caught by a wildcard, so a kind added to the schema later
        // arrives on the answer card — where it will be noticed — instead of
        // being quietly filed away by a rule nobody revisited.
        SessionUpdate::SessionInfoUpdate(_)
        | SessionUpdate::UsageUpdate(_)
        | SessionUpdate::AvailableCommandsUpdate(_)
        | SessionUpdate::CurrentModeUpdate(_)
        | SessionUpdate::ConfigOptionUpdate(_) => View::Housekeeping {
            text: format!("{update:?}"),
        },
        // A tool call, and every update to it, named individually rather
        // than left in the wildcard below (same reasoning as the bookkeeping
        // arm above): a person watching an agent work should see that it is
        // working, one line per call, rather than a `Debug` dump repeated
        // once per update.
        SessionUpdate::ToolCall(call) => View::ToolCall {
            id: call.tool_call_id.0.to_string(),
            title: Some(call.title.clone()),
            kind: Some(tool_kind(call.kind)),
            status: Some(tool_status(call.status)),
        },
        SessionUpdate::ToolCallUpdate(update) => View::ToolCall {
            id: update.tool_call_id.0.to_string(),
            title: update.fields.title.clone(),
            kind: update.fields.kind.map(tool_kind),
            status: update.fields.status.map(tool_status),
        },
        // Everything else — plans — has no rendering of its own yet, and is
        // shown as what it is.
        _ => plainly(update),
    }
}

/// The protocol's `ToolKind`, in the answer card's own words.
fn tool_kind(kind: ToolKind) -> ToolCallKind {
    match kind {
        ToolKind::Read => ToolCallKind::Read,
        ToolKind::Edit => ToolCallKind::Edit,
        ToolKind::Delete => ToolCallKind::Delete,
        ToolKind::Move => ToolCallKind::Move,
        ToolKind::Search => ToolCallKind::Search,
        ToolKind::Execute => ToolCallKind::Execute,
        ToolKind::Think => ToolCallKind::Think,
        ToolKind::Fetch => ToolCallKind::Fetch,
        ToolKind::SwitchMode => ToolCallKind::SwitchMode,
        ToolKind::Other | _ => ToolCallKind::Other,
    }
}

/// The protocol's `ToolCallStatus`, in the answer card's own words.
fn tool_status(status: ToolCallStatus) -> ToolCallState {
    match status {
        ToolCallStatus::InProgress => ToolCallState::InProgress,
        ToolCallStatus::Completed => ToolCallState::Completed,
        ToolCallStatus::Failed => ToolCallState::Failed,
        // `Pending` and anything the schema adds later share an arm: both
        // mean the call is not known to have started, which is the honest
        // reading of a status this build cannot name. `ToolCallStatus` is
        // `#[non_exhaustive]`, so the wildcard is required regardless.
        ToolCallStatus::Pending | _ => ToolCallState::Pending,
    }
}

/// The word a tool line's badge shows for its kind; `None` draws no badge.
pub const fn badge(kind: ToolCallKind) -> Option<&'static str> {
    match kind {
        ToolCallKind::Execute => Some("run"),
        ToolCallKind::Read => Some("read"),
        ToolCallKind::Edit => Some("edit"),
        ToolCallKind::Search => Some("find"),
        ToolCallKind::Fetch => Some("fetch"),
        ToolCallKind::Delete
        | ToolCallKind::Move
        | ToolCallKind::Think
        | ToolCallKind::SwitchMode
        | ToolCallKind::Other => None,
    }
}

/// The id chunks of one message share.
///
/// The protocol makes `messageId` optional at this version, and an agent
/// that omits it still streams a message that has to accumulate somewhere.
/// `fallback` groups those by kind instead: everything the agent says runs
/// together until something replaces it, which is right for a single reply
/// and is the best that can be done without an id to separate them.
fn chunk_id(chunk: &ContentChunk, fallback: &str) -> String {
    chunk
        .message_id
        .as_ref()
        .map_or_else(|| fallback.to_owned(), |id| id.0.to_string())
}

/// One content block's text, or `None` when it carries something else.
///
/// Only `Text` has words. An image or an embedded resource is not something
/// this card can draw yet, and inventing a sentence about it would be
/// showing something that was never sent.
fn text_of(content: &ContentBlock) -> Option<String> {
    match content {
        ContentBlock::Text(text) => Some(text.text.clone()),
        _ => None,
    }
}

/// A kind with no rendering of its own, shown as what it is.
fn plainly(update: &SessionUpdate) -> View {
    View::Plain {
        text: format!("{update:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The word a tool line's badge carries is decided here, never by the page.
    #[test]
    fn a_tool_line_is_badged_by_its_kind_in_the_cards_words() {
        assert_eq!(badge(ToolCallKind::Execute), Some("run"));
        assert_eq!(badge(ToolCallKind::Read), Some("read"));
        assert_eq!(badge(ToolCallKind::Edit), Some("edit"));
        assert_eq!(badge(ToolCallKind::Search), Some("find"));
        assert_eq!(badge(ToolCallKind::Fetch), Some("fetch"));
        for kind in [
            ToolCallKind::Delete,
            ToolCallKind::Move,
            ToolCallKind::Think,
            ToolCallKind::SwitchMode,
            ToolCallKind::Other,
        ] {
            assert_eq!(badge(kind), None, "{kind:?}");
        }
    }

    /// The defect this arm exists for: `{:?}` on a protocol struct shows a
    /// reader Rust syntax where the sentence should be. Observed live —
    /// 189 chunks of a real reply arrived and the answer card drew the structs.
    #[test]
    fn what_the_agent_said_is_drawn_as_words_not_as_a_struct() {
        let View::Streaming { text, .. } = view_of(&Told::FromAgent(
            None,
            crate::screens::answer::event::fixtures::named(),
        )) else {
            panic!("an agent's message chunk must stream");
        };
        assert_eq!(text, "here is what I found");
        assert!(
            !text.contains("ContentChunk") && !text.contains('{'),
            "the protocol's own syntax reached a person: {text}"
        );
    }

    /// Chunks of one message share an id, and that is what lets the answer card
    /// append rather than replace. Without it a person sees the last few
    /// words of a sentence and nothing before them.
    #[test]
    fn chunks_of_one_message_carry_the_same_id() {
        use agent_client_protocol_schema::v1::{ContentChunk, SessionUpdate};

        let chunk = |text: &str| {
            let mut c = ContentChunk::new(text.into());
            c.message_id = Some(agent_client_protocol_schema::v1::MessageId::new("m1"));
            AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(c)))
        };

        let (View::Streaming { id: first, .. }, View::Streaming { id: second, .. }) = (
            view_of(&Told::FromAgent(None, chunk("Hello "))),
            view_of(&Told::FromAgent(None, chunk("world"))),
        ) else {
            panic!("both chunks must stream");
        };
        assert_eq!(first, second, "chunks of one message must group");
    }

    /// The rule against the wildcard, checked directly: a tool call has a
    /// human-readable title (`ToolCall::title` is never optional), and it must
    /// reach the answer card as that title — never as `{:?}` of the struct,
    /// which is the defect this whole variant exists to fix.
    #[test]
    fn a_tool_call_is_shown_by_its_own_title_not_a_struct_dump() {
        use agent_client_protocol_schema::v1::{SessionUpdate, ToolCall, ToolCallStatus, ToolKind};
        let call = ToolCall::new("tc-1", "Read run log tail")
            .kind(ToolKind::Execute)
            .status(ToolCallStatus::InProgress);
        let event = AgentEvent::Named(Box::new(SessionUpdate::ToolCall(call)));

        let View::ToolCall {
            id,
            title,
            kind,
            status,
        } = view_of(&Told::FromAgent(None, event))
        else {
            panic!("a tool call must draw as a tool call");
        };
        assert_eq!(id, "tc-1");
        assert_eq!(title, Some("Read run log tail".to_owned()));
        assert_eq!(kind, Some(ToolCallKind::Execute));
        assert_eq!(status, Some(ToolCallState::InProgress));
    }

    /// A `ToolCallUpdate` may say nothing about the title — the protocol's
    /// own "unchanged" — and `view_of` has no memory of the original to fill
    /// it back in with. It must carry `None` rather than inventing a blank
    /// string, so the answer card keeps what it already showed for this id.
    #[test]
    fn a_tool_call_update_with_no_title_carries_none_rather_than_a_blank() {
        use agent_client_protocol_schema::v1::{
            SessionUpdate, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
        };

        let update = ToolCallUpdate::new(
            "tc-1",
            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
        );
        let event = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(update)));

        let View::ToolCall {
            id, title, status, ..
        } = view_of(&Told::FromAgent(None, event))
        else {
            panic!("a tool call update must draw as a tool call");
        };
        assert_eq!(id, "tc-1");
        assert_eq!(
            title, None,
            "an unchanged title must not become a blank one"
        );
        assert_eq!(status, Some(ToolCallState::Completed));
    }

    /// Two updates for the same `tool_call_id` are the identity the answer card
    /// updates by: this is what makes that identity stable across the wire
    /// translation the answer card relies on.
    #[test]
    fn two_updates_for_the_same_id_carry_the_same_id() {
        use agent_client_protocol_schema::v1::{
            SessionUpdate, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
        };

        let first = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new("tc-1", ToolCallUpdateFields::new().title("Reading a file")),
        )));
        let second = AgentEvent::Named(Box::new(SessionUpdate::ToolCallUpdate(
            ToolCallUpdate::new(
                "tc-1",
                ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
            ),
        )));

        let (View::ToolCall { id: id1, .. }, View::ToolCall { id: id2, .. }) = (
            view_of(&Told::FromAgent(None, first)),
            view_of(&Told::FromAgent(None, second)),
        ) else {
            panic!("both must draw as tool calls");
        };
        assert_eq!(id1, id2);
    }

    /// Session bookkeeping arrives after a reply is finished. Drawing it on the
    /// answer card takes the reply's place, which drops the reply —
    /// committed against the thing a person actually asked for.
    #[test]
    fn session_bookkeeping_is_kept_off_the_answer_card() {
        use agent_client_protocol_schema::v1::{SessionInfoUpdate, SessionUpdate};

        let info = AgentEvent::Named(Box::new(SessionUpdate::SessionInfoUpdate(
            SessionInfoUpdate::default(),
        )));
        assert!(
            matches!(
                view_of(&Told::FromAgent(None, info)),
                View::Housekeeping { .. }
            ),
            "a session title drawn over a reply erases what was asked for"
        );
    }

    /// The session the agent opened is a menu of permission modes and
    /// models. It arrives before a person has spoken, so drawing it means
    /// the first thing srava ever shows is a wall of JSON.
    #[test]
    fn what_the_agent_says_about_the_session_stays_off_the_answer_card() {
        let opened = AgentEvent::Bookkeeping(crate::screens::answer::event::Unrecognised::new(
            r#"{"sessionId":"7365a60e","modes":{"currentModeId":"auto"}}"#,
        ));
        assert!(
            matches!(
                view_of(&Told::FromAgent(None, opened)),
                View::Housekeeping { .. }
            ),
            "a menu of permission modes is not an answer to anything"
        );
    }

    /// Reasoning is not the answer, and a person must be able to tell.
    #[test]
    fn reasoning_is_kept_apart_from_the_answer() {
        use agent_client_protocol_schema::v1::{ContentChunk, SessionUpdate};

        let thought = AgentEvent::Named(Box::new(SessionUpdate::AgentThoughtChunk(
            ContentChunk::new("let me check".into()),
        )));
        assert!(
            matches!(
                view_of(&Told::FromAgent(None, thought)),
                View::Thinking { .. }
            ),
            "a thought drawn as the answer would misattribute it"
        );
    }

    #[test]
    fn a_kind_the_schema_could_not_name_is_shown_as_what_arrived() {
        let event = crate::screens::answer::event::fixtures::unnamed();
        let AgentEvent::Unnamed(raw) = &event else {
            panic!("the fixture is an unnamed event");
        };
        let expected = raw.as_str().to_owned();

        assert_eq!(
            view_of(&Told::FromAgent(None, event.clone())),
            View::Plain { text: expected }
        );
    }

    /// Structurally, nothing the core can show leaves without a view.
    #[test]
    fn every_kind_produces_something_to_draw() {
        let id = crate::screens::answer::ReplyId::new(1);

        let all = [
            Told::FromAgent(None, crate::screens::answer::event::fixtures::named()),
            Told::FromAgent(None, crate::screens::answer::event::fixtures::unnamed()),
            Told::FromAgent(Some(id), crate::screens::answer::event::fixtures::named()),
            Told::Superseded(id),
            Told::Abandoned(id),
            Told::AgentGone,
            Told::TurnFinished(id),
        ];

        // The array above is written by hand, and a hand-written list of
        // variants is exactly the thing that falls quietly behind the enum
        // it claims to cover — this test once passed against a
        // `Told` it did not name. So the list is made the compiler's
        // business: this match names every variant with no wildcard, so
        // adding one to `Told` stops the build here as well as at
        // `view_of`, and whoever adds it is told to extend the array.
        //
        // It proves the names are all present. It cannot prove each one was
        // constructed into `all` — nothing short of enumerating values can —
        // so the two are kept adjacent, and this comment is the reason why.
        for shown in &all {
            match shown {
                Told::FromAgent(..)
                | Told::Superseded(_)
                | Told::Abandoned(_)
                | Told::AgentGone
                | Told::TurnFinished(_) => {}
            }
        }

        // Asserted on the drawn content, not against `View::Nothing`. `view_of`
        // has no arm that yields `Nothing` — an empty face comes from
        // `Screen::default`, not from here — so comparing against it would hold
        // however `view_of` were rewritten, and a kind that produced an empty
        // string would still pass. "Nothing is dropped" is about a person seeing something.
        for shown in all {
            let drawn = view_of(&shown);
            let readable = match &drawn {
                View::Plain { text }
                | View::Message { text }
                | View::Streaming { text, .. }
                | View::Thinking { text, .. }
                | View::Housekeeping { text } => !text.trim().is_empty(),
                // `view_of` carries no memory (`TurnFinished` names only
                // the reply, never its words), so empty blocks are the one
                // shape it can honestly produce here — legitimately wordless,
                // because the words are the answer card's own to fill in once
                // the turn ends. What
                // this guards against is the shape "nothing is dropped" actually forbids: a
                // `Finished` that *claims* content — one or more blocks — but
                // one of them is blank text nobody could read.
                View::Finished { blocks } => blocks.iter().all(|block| {
                    use crate::screens::answer::markdown::Block;
                    match block {
                        Block::Para(text)
                        | Block::Heading(text)
                        | Block::Code(text)
                        | Block::Note(text) => !text.trim().is_empty(),
                        Block::List { items, .. } => {
                            !items.is_empty() && items.iter().all(|item| !item.trim().is_empty())
                        }
                        // A blank corner cell is ordinary; a table with no
                        // words in any cell is not.
                        Block::Table { header, rows } => header
                            .iter()
                            .chain(rows.iter().flatten())
                            .any(|cell| !cell.trim().is_empty()),
                    }
                }),
                // A `ToolCallUpdate` may carry `None` for `title` — the
                // protocol's own "unchanged" — and `view_of` has no table of
                // calls seen before to fill that in from (same reasoning as
                // `Finished`'s empty blocks above). Legitimately wordless the
                // same way: the answer card, which keeps that state, is where
                // the title comes from on redraw.
                View::ToolCall { .. } => true,
                View::Nothing => false,
            };
            assert!(
                readable,
                "{shown:?} produced nothing a person could read: {drawn:?}"
            );
        }
    }

    /// `every_kind_produces_something_to_draw`'s `Finished` arm checks that
    /// no block carries blank text, but `view_of` always hands it an empty
    /// `blocks: Vec::new()` (`reduce` fills those in), so that
    /// check never runs against a block the parser actually produced. This
    /// exercises the same predicate against real `markdown::parse` output,
    /// on inputs that are only a marker with nothing after it — the shape
    /// most likely to read as blank.
    #[test]
    fn carried_a_bare_marker_parses_to_readable_text_not_a_blank_block() {
        use crate::screens::answer::markdown::{Block, parse};

        for input in ["#", "- \n- ", "> NOTE:"] {
            let blocks = parse(input);
            assert!(
                !blocks.is_empty(),
                "input {input:?} produced no block at all"
            );
            for block in &blocks {
                let readable = match block {
                    Block::Para(text)
                    | Block::Heading(text)
                    | Block::Code(text)
                    | Block::Note(text) => !text.trim().is_empty(),
                    Block::List { items, .. } => {
                        !items.is_empty() && items.iter().all(|item| !item.trim().is_empty())
                    }
                    // A blank corner cell is ordinary; a table with no
                    // words in any cell is not.
                    Block::Table { header, rows } => header
                        .iter()
                        .chain(rows.iter().flatten())
                        .any(|cell| !cell.trim().is_empty()),
                };
                assert!(
                    readable,
                    "input {input:?} produced a block with nothing a person could read: {block:?}"
                );
            }
        }
    }
}
