//! What the answer card is showing, as a value.
//!
//! [`view_of`](crate::screens::answer::view::view_of) is a total function from one `Told` to
//! one `View`, and it is pure on purpose: that is what makes "nothing is dropped" checkable
//! with no screen present. But a per-event function cannot express a rule
//! about the event before it — whether this chunk continues the last message
//! or starts a new one, whether this update edits a tool line or adds one —
//! and those rules do not disappear when it declines to hold them. They fall
//! to whatever draws the result.
//!
//! They fell to the page's JavaScript, which is the one layer `cargo test`
//! cannot reach.
//! This module is where they live instead. `reduce` folds each
//! `Told` into a `Screen`, and the answer card draws a `Screen` rather than
//! merging deltas into state only it can see.

use std::fmt;

use crate::screens::answer::Told;

use crate::screens::answer::markdown::Block;
use crate::screens::answer::view::{self, ToolCallKind, ToolCallState, View};
use crate::screens::answer::wording;

/// Everything the answer card is currently showing.
///
/// The card draws two things: `face`, and while the agent works, the word
/// `working` gives for what it is doing. They are independent on purpose: a
/// tool call arriving while a reply streams must not replace it. `tools`
/// is not drawn on the card; it is the table of calls the word is read from,
/// since an update may name a call without its kind.
///
/// A field a person types into is not here. It arrives on its own route
/// (the answer page's `openField`), because what has been typed but not
/// sent is the surface's until it is reported, and a redraw must not replace
/// it. That is a matter of where a thing is drawn, which is the
/// surface's to decide.
///
/// `reply` is not drawn — it is the accumulator, kept apart from `face` on
/// purpose. `Face` holds exactly one thing at a time, so if the streamed
/// text lived only in `Face::Streaming`, any face change (an ended turn's
/// own `View::Message`, `View::Housekeeping`, and so on landing on `face`
/// while a reply is still streaming behind it) would silently wipe it. That
/// happened: `Superseded` falls through to `View::Message`, and the accumulated
/// head of the reply disappeared, so a later `TurnFinished` parsed a
/// fragment beginning mid-sentence — worse than parsing nothing, because it
/// reads as a real, complete answer. The shell's original accumulator was a
/// `Mutex<Reply>` independent of what was drawn for the same reason; this
/// restores that separation inside `Screen`.
///
/// `Debug` is hand-written rather than derived: `face` and `reply` can hold
/// a person's spoken words or the agent's own text, and those must
/// never reach a log, stdout, stderr or a `Debug` impl (see
/// `surface/src/surfaces/answer`'s `AnswerPresent`, the existing precedent).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Screen {
    pub face: Face,
    pub tools: Vec<ToolLine>,
    /// What the agent is doing now; `None` once its reply streams, and
    /// between turns.
    pub doing: Option<Doing>,
    reply: Option<Reply>,
}

impl Screen {
    /// The word the card shows while the agent works (`wording::working`);
    /// `None` while its reply streams, and once its turn is over.
    pub fn working(&self) -> Option<&'static str> {
        match self.doing.as_ref()? {
            Doing::Thinking => Some(wording::THINKING),
            Doing::Calling(id) => Some(wording::working(
                self.tools.iter().find(|t| t.id == *id).and_then(|t| t.kind),
            )),
        }
    }

    /// Whether the card would draw nothing: no face, and no word.
    pub fn blank(&self) -> bool {
        self.face == Face::Nothing && self.working().is_none()
    }
}

/// What the agent is doing now: reasoning, or the tool call it made or
/// started last, by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doing {
    Thinking,
    Calling(String),
}

impl fmt::Debug for Screen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Screen")
            .field("face", &self.face)
            .field("tools", &self.tools.len())
            .field("doing", &self.doing)
            .field("reply", &self.reply.is_some())
            .finish()
    }
}

/// The reply accumulator, held apart from `Face` so a face change elsewhere
/// cannot wipe it. See [`Screen::reply`]'s doc comment for why this exists.
#[derive(Clone, PartialEq, Eq)]
struct Reply {
    id: String,
    text: String,
}

/// The one thing on the answer card's face. Exactly one at a time.
///
/// `Debug` is hand-written for the same reason as [`Screen`]: several
/// variants carry a person's spoken words or the agent's own text, which
/// must never reach a log, stdout, stderr or a `Debug` impl.
#[derive(Clone, PartialEq, Eq, Default)]
pub enum Face {
    /// The card's face is empty.
    #[default]
    Nothing,
    /// A reply being written, accumulated rather than replaced.
    Streaming {
        id: String,
        text: String,
    },
    /// A reply whose turn has ended, parsed as a whole.
    Finished {
        blocks: Vec<Block>,
    },
    Message {
        text: String,
    },
    /// A kind this build has no rendering for, shown as what it is.
    Plain {
        text: String,
    },
}

impl fmt::Debug for Face {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Face::Nothing => f.write_str("Nothing"),
            Face::Streaming { id, .. } => f
                .debug_struct("Streaming")
                .field("id", id)
                .finish_non_exhaustive(),
            Face::Finished { blocks } => f
                .debug_struct("Finished")
                .field("blocks", &blocks.len())
                .finish(),
            Face::Message { .. } => f.debug_struct("Message").finish_non_exhaustive(),
            Face::Plain { .. } => f.debug_struct("Plain").finish_non_exhaustive(),
        }
    }
}

/// One tool call's line.
///
/// `title` is a `String` and not an `Option`: a line with no title has
/// nothing to show, so a line is only created once one has arrived.
///
/// `Debug` is hand-written for the same reason as [`Screen`] and [`Face`]:
/// `title` is agent-authored, and an agent routinely titles a tool call with
/// a file path or the shell command it is about to run — exactly the kind of
/// text that must never reach a log, stdout, stderr or a `Debug` impl.
#[derive(Clone, PartialEq, Eq)]
pub struct ToolLine {
    pub id: String,
    pub title: String,
    pub kind: Option<ToolCallKind>,
    pub status: ToolCallState,
}

impl fmt::Debug for ToolLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolLine")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Fold what the core showed into what the answer card shows.
///
/// Total, like `view_of` and for the same reason: every `Told` leaves a
/// `Screen` that can be drawn.
pub fn reduce(screen: &mut Screen, shown: &Told) {
    // A turn's ending is handled first, and it clears the tool lines on
    // every one of them — a turn's tools end with it however it ended, or a
    // later question shows the tools of the turns before it.
    //
    // Only a clean ending is parsed: a reply whose turn did not cleanly end
    // is never parsed and stays plain. `Abandoned`, not `Superseded`,
    // is the moment to discard: cancelling
    // is a request, and the agent goes on streaming until it acknowledges,
    // so clearing at `Superseded` empties a buffer that immediately refills.
    match shown {
        Told::TurnFinished(_) => {
            screen.tools.clear();
            screen.doing = None;
            // The buffer, not `screen.face`: a face change since the last
            // chunk (an ended turn's own message, a housekeeping line) must
            // not have wiped what was accumulated. See `Screen::reply`.
            let text = screen.reply.take().map(|r| r.text).unwrap_or_default();
            // An empty buffer is `Finished` with no blocks rather than
            // invented content.
            let blocks = if text.is_empty() {
                Vec::new()
            } else {
                crate::screens::answer::markdown::parse(&text)
            };
            screen.face = Face::Finished { blocks };
            return;
        }
        Told::Abandoned(_) | Told::AgentGone => {
            screen.tools.clear();
            screen.doing = None;
            // Discarded, not parsed. The buffer is dropped here; the face is
            // replaced below by whatever `view_of` says this ending looks
            // like, whether or not a reply happened to be streaming.
            screen.reply = None;
        }
        // The tools go and the buffer stays, which is the one ending where
        // those two part company. A turn's tools end with the turn, and
        // supersession is how a turn ends when a newer question replaces it;
        // the reply is a separate matter, kept until `Abandoned`
        // because the agent goes on streaming the tail until it acknowledges.
        Told::Superseded(_) => {
            screen.tools.clear();
            screen.doing = None;
        }
        Told::FromAgent(..) => {}
    }

    let view = view::view_of(shown);
    match view {
        View::Message { text } => screen.face = Face::Message { text },
        View::Plain { text } | View::Housekeeping { text } => {
            screen.face = Face::Plain { text };
        }
        View::Nothing => screen.face = Face::Nothing,
        View::Streaming { id, text } => {
            push(screen, &id, &text);
            screen.doing = None;
        }
        // The card shows that the agent is thinking, never what: its
        // reasoning is the conversation's to draw, and the face keeps
        // whatever reply stood there.
        View::Thinking { .. } => screen.doing = Some(Doing::Thinking),
        View::ToolCall {
            id,
            title,
            kind,
            status,
        } => {
            if merge_tool(&mut screen.tools, &id, title, kind, status) {
                screen.doing = Some(Doing::Calling(id));
            }
        }
        // `view_of` returns `Finished` with no blocks — it is stateless and
        // cannot parse a reply it never saw whole. The clean-ending arm
        // above has already drawn the parsed one and returned, so reaching
        // here means an ending with nothing accumulated.
        View::Finished { blocks } => screen.face = Face::Finished { blocks },
    }
}

/// A tool call's line, added or edited in place.
///
/// The identity is `id`: however many messages name it, there is
/// one line. Each of `title`, `kind` and `status` may be absent, which is the
/// protocol's own "unchanged" — `view_of` is stateless and cannot resolve it,
/// so this is where the previous value is kept.
///
/// An update for an id never seen, carrying no title, creates nothing: a line
/// exists to show words, and there are none. The conversation beside the
/// sessions list keeps its tool lines by the same rule.
///
/// Says whether the call is now the current one: it was just made, whatever
/// status it came with, or just started. An update saying again that a call
/// is running starts nothing, and a call finishing leaves the current one as
/// it was.
pub(crate) fn merge_tool(
    tools: &mut Vec<ToolLine>,
    id: &str,
    title: Option<String>,
    kind: Option<ToolCallKind>,
    status: Option<ToolCallState>,
) -> bool {
    if let Some(line) = tools.iter_mut().find(|t| t.id == id) {
        if let Some(title) = title {
            line.title = title;
        }
        if kind.is_some() {
            line.kind = kind;
        }
        let was = line.status;
        if let Some(status) = status {
            line.status = status;
        }
        return was != ToolCallState::InProgress && line.status == ToolCallState::InProgress;
    }
    let Some(title) = title else { return false };
    tools.push(ToolLine {
        id: id.to_owned(),
        title,
        kind,
        // A call whose first message says nothing about its status is not
        // known to have started, which is what `Pending` means.
        status: status.unwrap_or(ToolCallState::Pending),
    });
    true
}

/// Append a chunk of the reply, starting a new message when it belongs to a
/// different one: a change of id starts over. Reasoning never reaches here,
/// so a thought streamed under the reply's id cannot run into it.
///
/// Writes both `screen.reply`, the accumulator, and `screen.face`, the
/// drawing of it — kept in step here, but only `reply` survives a face
/// change made elsewhere (see [`Screen::reply`]'s doc comment).
fn push(screen: &mut Screen, id: &str, text: &str) {
    match &mut screen.reply {
        Some(r) if r.id == id => {
            r.text.push_str(text);
        }
        _ => {
            screen.reply = Some(Reply {
                id: id.to_owned(),
                text: text.to_owned(),
            });
        }
    }
    let r = screen.reply.as_ref().expect("just set above");
    screen.face = Face::Streaming {
        id: r.id.clone(),
        text: r.text.clone(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The agent leaving is a message a person reads, not a silent state.
    #[test]
    fn a_lost_agent_is_a_message_on_the_face() {
        let mut screen = Screen::default();
        reduce(&mut screen, &Told::AgentGone);
        let Face::Message { text } = &screen.face else {
            panic!("a lost agent must be a message");
        };
        assert!(text.contains("no longer available"));
    }

    /// Builds a `Told` carrying one chunk of an agent message.
    fn chunk(id: &str, text: &str) -> Told {
        use crate::screens::answer::event::AgentEvent;
        use agent_client_protocol_schema::v1::{ContentChunk, MessageId, SessionUpdate};
        let mut c = ContentChunk::new(text.into());
        c.message_id = Some(MessageId::new(id));
        Told::FromAgent(
            None,
            AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(c))),
        )
    }

    /// The same, but carrying no `messageId` at all — `view.rs`'s `chunk_id`
    /// falls both back to the same constant (`"message"`), so two chunks
    /// built this way land under one id exactly as two real messages would
    /// if the agent omitted it. Used to exercise the prepend hazard: a
    /// leftover buffer under that same fallback id silently running into
    /// the next reply.
    fn chunk_with_no_id(text: &str) -> Told {
        use crate::screens::answer::event::AgentEvent;
        use agent_client_protocol_schema::v1::{ContentChunk, SessionUpdate};
        let c = ContentChunk::new(text.into());
        Told::FromAgent(
            None,
            AgentEvent::Named(Box::new(SessionUpdate::AgentMessageChunk(c))),
        )
    }

    /// The same, for the agent's reasoning rather than its answer.
    fn thought(id: &str, text: &str) -> Told {
        use crate::screens::answer::event::AgentEvent;
        use agent_client_protocol_schema::v1::{ContentChunk, MessageId, SessionUpdate};
        let mut c = ContentChunk::new(text.into());
        c.message_id = Some(MessageId::new(id));
        Told::FromAgent(
            None,
            AgentEvent::Named(Box::new(SessionUpdate::AgentThoughtChunk(c))),
        )
    }

    /// The reply a turn ending names.
    fn finished() -> crate::screens::answer::ReplyId {
        crate::screens::answer::ReplyId::new(1)
    }

    /// The defect this exists for: replacing on each chunk shows a person the
    /// last few words of a sentence and nothing before them.
    #[test]
    fn chunks_sharing_an_id_accumulate() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "Hello "));
        reduce(&mut screen, &chunk("m1", "world"));
        assert_eq!(
            screen.face,
            Face::Streaming {
                id: "m1".to_owned(),
                text: "Hello world".to_owned(),
            }
        );
    }

    #[test]
    fn a_change_of_id_starts_a_new_message() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "first"));
        reduce(&mut screen, &chunk("m2", "second"));
        let Face::Streaming { id, text, .. } = &screen.face else {
            panic!("a chunk must stream");
        };
        assert_eq!(id, "m2");
        assert_eq!(text, "second", "the previous message must not run on");
    }

    /// A reply and a thought can carry the same id. The card says the agent
    /// is thinking and never draws the thought: it neither replaces the
    /// reply nor runs into it.
    #[test]
    fn reasoning_is_a_word_on_the_card_never_its_text() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "the answer"));
        reduce(&mut screen, &thought("m1", "the reasoning"));
        assert_eq!(screen.working(), Some("Thinking"));
        reduce(&mut screen, &chunk("m1", " goes on"));
        assert_eq!(
            screen.face,
            Face::Streaming {
                id: "m1".to_owned(),
                text: "the answer goes on".to_owned(),
            }
        );
    }

    use crate::screens::answer::event::AgentEvent;
    use agent_client_protocol_schema::v1::{
        SessionUpdate, ToolCall, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
    };

    fn shown(update: SessionUpdate) -> Told {
        Told::FromAgent(None, AgentEvent::Named(Box::new(update)))
    }

    /// 33 updates for 7 calls must be 7 lines, not 33.
    #[test]
    fn an_update_edits_the_line_it_names_rather_than_adding_one() {
        let mut screen = Screen::default();
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCall(
                ToolCall::new("tc-1", "Read the log")
                    .kind(ToolKind::Read)
                    .status(ToolCallStatus::Pending),
            )),
        );
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "tc-1",
                ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
            ))),
        );
        assert_eq!(screen.tools.len(), 1, "one call is one line");
        assert_eq!(screen.tools[0].status, ToolCallState::Completed);
    }

    /// The protocol's "unchanged". A `None` title must keep what the line
    /// already showed — blanking it loses the only words a person can read.
    #[test]
    fn an_update_naming_no_title_keeps_the_one_already_shown() {
        let mut screen = Screen::default();
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCall(
                ToolCall::new("tc-1", "Read the log").kind(ToolKind::Read),
            )),
        );
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "tc-1",
                ToolCallUpdateFields::new().status(ToolCallStatus::InProgress),
            ))),
        );
        assert_eq!(screen.tools[0].title, "Read the log");
        assert_eq!(screen.tools[0].kind, Some(ToolCallKind::Read));
    }

    /// Two calls are two lines, in the order they arrived.
    #[test]
    fn two_calls_are_two_lines_in_arrival_order() {
        let mut screen = Screen::default();
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCall(ToolCall::new("a", "first"))),
        );
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCall(ToolCall::new("b", "second"))),
        );
        let ids: Vec<&str> = screen.tools.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    /// An update for an id never seen carries no title, so there is nothing
    /// to draw. It must not create a line with a blank where words go.
    #[test]
    fn an_update_for_an_unknown_id_with_no_title_creates_no_line() {
        let mut screen = Screen::default();
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "never-seen",
                ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
            ))),
        );
        assert!(
            screen.tools.is_empty(),
            "a line with no title shows nothing"
        );
    }

    /// A tool call must not replace a reply streaming at the same time:
    /// the agent thinks, calls a tool, keeps writing.
    #[test]
    fn a_tool_call_leaves_a_streaming_reply_alone() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "working on it"));
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCall(ToolCall::new("a", "Read"))),
        );
        let Face::Streaming { text, .. } = &screen.face else {
            panic!("the reply must survive a tool call");
        };
        assert_eq!(text, "working on it");
        assert_eq!(screen.tools.len(), 1);
    }

    /// A reply is parsed once, as a whole, and only when the turn
    /// finished cleanly.
    #[test]
    fn a_finished_turn_parses_what_was_accumulated() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "# Title\n\nsome prose"));
        reduce(&mut screen, &Told::TurnFinished(finished()));
        let Face::Finished { blocks } = &screen.face else {
            panic!("a finished turn must draw as finished");
        };
        assert_eq!(blocks.first(), Some(&Block::Heading("Title".to_owned())));
    }

    /// A reply whose turn did not cleanly end is never parsed. Its text
    /// must also not survive to prepend onto the next reply. Both
    /// chunks carry no `messageId`, landing under the same fallback id
    /// (`view.rs`'s `chunk_id`), exactly as two real messages would if the
    /// agent omitted it — a leftover buffer left in place would prepend.
    #[test]
    fn an_abandoned_turn_is_not_parsed_and_leaves_nothing_behind() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk_with_no_id("# abandoned"));
        reduce(&mut screen, &Told::Abandoned(finished()));
        assert!(
            !matches!(screen.face, Face::Finished { .. }),
            "an abandoned reply must not be parsed"
        );
        reduce(&mut screen, &chunk_with_no_id("the next reply"));
        let Face::Streaming { text, .. } = &screen.face else {
            panic!("the next reply must stream");
        };
        assert_eq!(text, "the next reply", "abandoned text must not prepend");
    }

    /// The mirror image of the abandoned case and the most valuable
    /// test in this module: cancelling is a request, not an act, and the
    /// agent goes on streaming the abandoned reply until it acknowledges
    /// (`Abandoned`). `Superseded` falls through to `View::Message`, and if
    /// the accumulator lived only in `Face::Streaming` that assignment would
    /// silently wipe the head of the reply — worse than losing nothing,
    /// because the surviving tail reads as a complete answer.
    #[test]
    fn a_superseded_turn_keeps_the_buffer_for_the_tail_to_join() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "the head of the reply"));
        reduce(&mut screen, &Told::Superseded(finished()));
        reduce(&mut screen, &chunk("m1", " and the tail"));
        reduce(&mut screen, &Told::TurnFinished(finished()));
        let Face::Finished { blocks } = &screen.face else {
            panic!("a finished turn must draw as finished");
        };
        assert_eq!(
            blocks.first(),
            Some(&Block::Para(
                "the head of the reply and the tail".to_owned()
            )),
            "the head must survive `Superseded`, not just the tail"
        );
    }

    /// The line `TurnFinished` turns on: it must read the text from
    /// `screen.reply`, not from `screen.face`. Here a face change
    /// (`Superseded`, falling through to `View::Message`) is the *last*
    /// event before the clean ending — no tail chunk follows to make the two
    /// agree again — so a version that parsed `screen.face` instead would
    /// find `Face::Message` and finish with nothing, silently dropping a
    /// reply that was never abandoned.
    #[test]
    fn a_finished_turn_parses_the_buffer_not_the_face() {
        let mut screen = Screen::default();
        reduce(&mut screen, &chunk("m1", "the whole reply"));
        reduce(&mut screen, &Told::Superseded(finished()));
        reduce(&mut screen, &Told::TurnFinished(finished()));
        let Face::Finished { blocks } = &screen.face else {
            panic!("a finished turn must draw as finished");
        };
        assert_eq!(
            blocks.first(),
            Some(&Block::Para("the whole reply".to_owned()))
        );
    }

    /// Tool lines do not outlive the turn that made them, however it
    /// ended. Without this a third question shows the tools of the first two.
    #[test]
    fn a_turn_ending_forgets_its_tool_lines() {
        for ending in [
            Told::TurnFinished(finished()),
            Told::Abandoned(finished()),
            Told::Superseded(finished()),
            Told::AgentGone,
        ] {
            let mut screen = Screen::default();
            reduce(
                &mut screen,
                &shown(SessionUpdate::ToolCall(ToolCall::new("a", "Read"))),
            );
            assert_eq!(screen.tools.len(), 1);
            reduce(&mut screen, &ending);
            assert!(screen.tools.is_empty(), "tools survived {ending:?}");
        }
    }

    /// A turn that ended with nothing streamed is `Finished` with no blocks
    /// rather than invented content.
    #[test]
    fn a_turn_with_nothing_streamed_finishes_with_no_blocks() {
        let mut screen = Screen::default();
        reduce(&mut screen, &Told::TurnFinished(finished()));
        assert_eq!(screen.face, Face::Finished { blocks: Vec::new() });
    }

    fn call(id: &str, kind: ToolKind) -> Told {
        shown(SessionUpdate::ToolCall(
            ToolCall::new(id.to_owned(), "a call").kind(kind),
        ))
    }

    fn started(id: &str) -> Told {
        shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            id.to_owned(),
            ToolCallUpdateFields::new().status(ToolCallStatus::InProgress),
        )))
    }

    /// The card names what the agent does by the current call's kind, in
    /// its own words, and a kind it has no word for is working.
    #[test]
    fn the_card_says_what_the_current_call_does() {
        for (kind, word) in [
            (ToolKind::Execute, "Running"),
            (ToolKind::Read, "Reading"),
            (ToolKind::Edit, "Editing"),
            (ToolKind::Search, "Searching"),
            (ToolKind::Fetch, "Fetching"),
            (ToolKind::Think, "Thinking"),
            (ToolKind::Delete, "Working"),
            (ToolKind::Move, "Working"),
            (ToolKind::SwitchMode, "Working"),
            (ToolKind::Other, "Working"),
        ] {
            let mut screen = Screen::default();
            reduce(&mut screen, &call("a", kind));
            assert_eq!(screen.working(), Some(word), "{kind:?}");
        }
    }

    /// A call started later is current, but not one only said again to be
    /// running; one finishing leaves the current call as it was, rather
    /// than naming a call that is done.
    #[test]
    fn the_word_follows_the_call_made_or_started_last() {
        let mut screen = Screen::default();
        reduce(&mut screen, &call("a", ToolKind::Read));
        reduce(&mut screen, &call("b", ToolKind::Execute));
        assert_eq!(screen.working(), Some("Running"));
        reduce(&mut screen, &started("a"));
        assert_eq!(screen.working(), Some("Reading"));
        reduce(&mut screen, &started("b"));
        assert_eq!(screen.working(), Some("Running"));
        // An update that says again what `a` already is starts nothing.
        reduce(&mut screen, &started("a"));
        assert_eq!(screen.working(), Some("Running"));
        reduce(
            &mut screen,
            &shown(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
                "b",
                ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
            ))),
        );
        assert_eq!(screen.working(), Some("Running"));
    }

    /// The word goes once the reply streams, and comes back if the agent
    /// goes back to work.
    #[test]
    fn the_word_goes_when_the_reply_streams() {
        let mut screen = Screen::default();
        reduce(&mut screen, &thought("t1", "hmm"));
        assert_eq!(screen.working(), Some("Thinking"));
        reduce(&mut screen, &chunk("m1", "Here"));
        assert_eq!(screen.working(), None);
        reduce(&mut screen, &call("a", ToolKind::Search));
        assert_eq!(screen.working(), Some("Searching"));
    }

    /// A card with no face but a word is not blank: closing the field over
    /// it brings it back rather than taking it down.
    #[test]
    fn a_card_with_only_a_word_is_not_blank() {
        let mut screen = Screen::default();
        assert!(screen.blank());
        reduce(&mut screen, &thought("t1", "hmm"));
        assert_eq!(screen.face, Face::Nothing);
        assert!(!screen.blank());
    }

    /// No word outlives its turn, however it ended.
    #[test]
    fn a_turn_ending_takes_the_word_with_it() {
        for ending in [
            Told::TurnFinished(finished()),
            Told::Abandoned(finished()),
            Told::Superseded(finished()),
            Told::AgentGone,
        ] {
            let mut screen = Screen::default();
            reduce(&mut screen, &thought("t1", "hmm"));
            reduce(&mut screen, &ending);
            assert_eq!(screen.working(), None, "{ending:?}");
        }
    }
}
