//! The conversation a person opens beside the sessions list: one session's
//! exchanges, from what the agent replayed when it was loaded
//! (Session Manager's `Open::replay`) and every turn Turn View has shown
//! for it since (`Kept`).
//!
//! An exchange is what a person asked and what the agent answered, read
//! as the answer card reads it (`view::from_agent`): the reply's words, its
//! reasoning, each tool call's line, and, as text, whatever has no drawing
//! of its own — a plan, an image, what srava cannot name. Only the session's
//! bookkeeping is left out, as the card leaves it off its face; while a
//! reply is read here instead of on the card, the card's edge logs it
//! (`answer::turns::Delivery::elsewhere`).

use core::fmt;

use srava_turn_view::{ContentBlock, Said, SessionId, SessionUpdate, Turn, TurnId, TurnState};

use crate::screens::answer::screen::{Doing, ToolLine, merge_tool};
use crate::screens::answer::turns::event_of;
use crate::screens::answer::view::{self, View};
use crate::screens::answer::wording;

/// One thing asked, and what came of it.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Exchange {
    /// What a person asked, as words; empty for a reply the replay began
    /// with no question before it.
    pub(crate) asked: String,
    /// The reply's words as they arrived, unparsed.
    pub(crate) reply: String,
    /// The agent's reasoning as it arrived: not the reply, and drawn apart.
    pub(crate) thinking: String,
    /// Each tool call's line, once, in the order called, as the card keeps
    /// it (`screen::merge_tool`).
    pub(crate) tools: Vec<ToolLine>,
    /// What the agent was doing last: reasoning, or the call it made or
    /// started last. A reply streaming leaves it as it was.
    pub(crate) doing: Option<Doing>,
    /// Each thing said that has no drawing of its own, as text, in order.
    pub(crate) plain: Vec<String>,
    pub(crate) state: Exchanged,
    /// The last region the person drew over while asking, cut out: what
    /// they pointed at, when they marked something.
    pub(crate) mark: Option<Mark>,
}

impl Exchange {
    /// Whether the agent has said anything to it yet: until it has, what a
    /// person sends next is more of the same question.
    fn answered(&self) -> bool {
        !(self.reply.is_empty()
            && self.thinking.is_empty()
            && self.tools.is_empty()
            && self.plain.is_empty())
    }
}

/// A region a person drew over, cut out, as Prompt Builder sent it: an
/// image whose `_meta` names the mark (`prompt-builder/docs/design.md` §1).
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Mark {
    pub(crate) mime: String,
    /// Base64, as sent.
    pub(crate) data: String,
}

/// The newest of a session's exchanges, as a list row shows it: how the
/// last reply begins, whether it is still coming, and what was marked.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Recent {
    /// What the person last asked, on one line.
    pub(crate) asked: Option<String>,
    pub(crate) reply: Option<String>,
    pub(crate) running: bool,
    pub(crate) mark: Option<Mark>,
}

/// How much of the last reply a row carries: more than its two lines hold,
/// so the page's clamp, not this, is where it is cut.
const PREVIEW_CHARS: usize = 240;

/// A session's row, from its exchanges.
pub(crate) fn recent(all: &[Exchange]) -> Recent {
    let Some(last) = all.last() else {
        return Recent::default();
    };
    let line = |text: &str| {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!words.is_empty()).then(|| words.chars().take(PREVIEW_CHARS).collect())
    };
    Recent {
        // The latest question the person asked, even when the latest
        // exchange is a reply the replay began with no question before it.
        asked: all.iter().rev().find_map(|exchange| line(&exchange.asked)),
        reply: line(&last.reply),
        running: last.state == Exchanged::Running,
        mark: last.mark.clone(),
    }
}

/// What heads a conversation.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Heading {
    /// What the person first asked in it, on one line — a person names a
    /// conversation by their own words — or, with nothing asked known, the
    /// agent's title.
    pub(crate) title: Option<String>,
    /// The agent's title, beneath, when it says something else: it is the
    /// agent's, and srava does not hide it (`docs/design.md` §2).
    pub(crate) agent: Option<String>,
}

/// Whether each is there, never the words.
impl fmt::Debug for Heading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Heading")
            .field("title", &self.title.is_some())
            .field("agent", &self.agent.is_some())
            .finish()
    }
}

/// A conversation's heading, from its exchanges and the agent's title.
pub(crate) fn heading(all: &[Exchange], agent: Option<String>) -> Heading {
    let first = all.iter().find_map(|exchange| {
        let words = exchange
            .asked
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        (!words.is_empty()).then_some(words)
    });
    match first {
        Some(asked) => Heading {
            agent: agent.filter(|title| *title != asked),
            title: Some(asked),
        },
        None => Heading {
            title: agent,
            agent: None,
        },
    }
}

/// Where an exchange is.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) enum Exchanged {
    /// Over, or replayed: nothing more will come.
    #[default]
    Done,
    /// Its turn is still running; the reply is still arriving.
    Running,
    /// Over, and a person needs telling how: in words.
    Stopped(String),
}

/// The kind, never the words: a refusal's carries the agent's message.
impl fmt::Debug for Exchanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Done => "Done",
            Self::Running => "Running",
            Self::Stopped(_) => "Stopped(..)",
        })
    }
}

/// Shape only: every field but the state is a person's words or the
/// agent's.
impl fmt::Debug for Exchange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Exchange")
            .field("asked", &self.asked.len())
            .field("reply", &self.reply.len())
            .field("thinking", &self.thinking.len())
            .field("tools", &self.tools.len())
            .field("doing", &self.doing)
            .field("plain", &self.plain.len())
            .field("running", &(self.state == Exchanged::Running))
            .field("marked", &self.mark.is_some())
            .finish()
    }
}

/// The conversation of one session: its replay, then the exchanges kept
/// of its turns (`Kept::of`), in order.
pub(crate) fn exchanges(replay: &[SessionUpdate], kept: &[Exchange]) -> Vec<Exchange> {
    let mut all: Vec<Exchange> = Vec::new();
    // Whether the question being replayed has shown a picture yet. A prompt
    // from the chord is its words, then its screens, then where the pointer
    // was — text srava wrote for the agent, not what the person asked — so
    // only the text before the first picture is the question.
    let mut pictured = false;
    for update in replay {
        if let SessionUpdate::UserMessageChunk(chunk) = update {
            let words = text_of(&chunk.content);
            let mark = mark_of(&chunk.content);
            let picture = matches!(chunk.content, ContentBlock::Image(_));
            if words.is_none() && !picture {
                continue;
            }
            // A question goes on until the agent answers; then the next
            // thing a person sent is the next question.
            let asking = all.last().is_some_and(|last| !last.answered());
            if !asking {
                all.push(Exchange::default());
                pictured = false;
            }
            if let Some(last) = all.last_mut() {
                if let Some(words) = words.filter(|_| !pictured) {
                    last.asked.push_str(words);
                }
                pictured |= picture;
                if mark.is_some() {
                    last.mark = mark;
                }
            }
        } else {
            let seen = view::from_update(update);
            if drawn(&seen) {
                // The last exchange, or a new one with no question when the
                // replay begins with an answer.
                if all.is_empty() {
                    all.push(Exchange::default());
                }
                if let Some(last) = all.last_mut() {
                    told(last, seen);
                }
            }
        }
    }
    all.extend(kept.iter().cloned());
    all
}

/// Whether the conversation draws what the agent said: all but the
/// session's bookkeeping, and the endings a turn's own state says.
const fn drawn(view: &View) -> bool {
    match view {
        View::Streaming { .. }
        | View::Thinking { .. }
        | View::ToolCall { .. }
        | View::Plain { .. }
        | View::Message { .. } => true,
        View::Housekeeping { .. } | View::Finished { .. } | View::Nothing => false,
    }
}

/// One thing the agent said, added to the exchange it answers.
fn told(exchange: &mut Exchange, view: View) {
    match view {
        View::Streaming { text, .. } => exchange.reply.push_str(&text),
        View::Thinking { text, .. } => {
            exchange.thinking.push_str(&text);
            exchange.doing = Some(Doing::Thinking);
        }
        View::ToolCall {
            id,
            title,
            kind,
            status,
        } => {
            if merge_tool(&mut exchange.tools, &id, title, kind, status) {
                exchange.doing = Some(Doing::Calling(id));
            }
        }
        View::Plain { text } | View::Message { text } => exchange.plain.push(text),
        View::Housekeeping { .. } | View::Finished { .. } | View::Nothing => {}
    }
}

/// What the closed row over an exchange's reasoning and tool lines says;
/// `None` when it has neither, and there is no row.
///
/// While its turn runs, what the agent is doing now: the current call's
/// title, or that it is thinking. Once over — or while it runs a call with
/// no title to name it by — how many calls it made, or, having made none,
/// that it reasoned.
pub(crate) fn steps(exchange: &Exchange) -> Option<String> {
    if exchange.tools.is_empty() && exchange.thinking.is_empty() {
        return None;
    }
    if exchange.state == Exchanged::Running {
        let now = match &exchange.doing {
            Some(Doing::Thinking) => Some(wording::THINKING.to_owned()),
            Some(Doing::Calling(id)) => exchange
                .tools
                .iter()
                .find(|t| t.id == *id && !t.title.is_empty())
                .map(|t| t.title.clone()),
            None => None,
        };
        if let Some(now) = now {
            return Some(now);
        }
    }
    Some(match exchange.tools.len() {
        0 => REASONED.to_owned(),
        1 => ONE_STEP.to_owned(),
        n => format!("{n} {STEPS}"),
    })
}

/// An exchange's row, over, when the agent made no call and only reasoned.
pub(crate) const REASONED: &str = "Reasoning";

/// An exchange's row, over, when the agent made one call.
pub(crate) const ONE_STEP: &str = "1 step";

/// An exchange's row, over, after the number of calls the agent made.
pub(crate) const STEPS: &str = "steps";

fn state_of(state: &TurnState) -> Exchanged {
    match state {
        TurnState::Running => Exchanged::Running,
        TurnState::Ended(reason) => {
            wording::stopped(*reason).map_or(Exchanged::Done, Exchanged::Stopped)
        }
        TurnState::Superseded => Exchanged::Stopped(wording::SUPERSEDED.to_owned()),
        TurnState::Failed(failure) => Exchanged::Stopped(wording::failed(failure)),
        TurnState::AgentGone => Exchanged::Stopped(wording::AGENT_GONE.to_owned()),
    }
}

/// The words a turn asked: its first text block, as the answer card heads
/// its reply with. What a chord's prompt carries after it — screens, where
/// the pointer was — is the agent's to read, not the conversation's.
fn asked_words(turn: &Turn) -> String {
    turn.asked
        .iter()
        .find_map(|block| text_of(block).map(str::to_owned))
        .unwrap_or_default()
}

/// An image Prompt Builder cut out of a mark, and no other image: a screen
/// is sent whole beside it, and is not what was pointed at.
fn mark_of(content: &ContentBlock) -> Option<Mark> {
    let ContentBlock::Image(image) = content else {
        return None;
    };
    srava_prompt_builder::mark_of(image.meta.as_ref()).map(|_| Mark {
        mime: image.mime_type.clone(),
        data: image.data.clone(),
    })
}

fn text_of(content: &ContentBlock) -> Option<&str> {
    match content {
        ContentBlock::Text(text) => Some(&text.text),
        _ => None,
    }
}

/// Every turn Turn View has shown, kept per session as the exchange the
/// conversation draws of it: Turn View shows a turn only while it runs and
/// until a later one begins, and the conversation is all of them. Only what
/// is drawn is kept — a prompt's screens are not — and each turn is read
/// only for what it said since it was last kept.
#[derive(Default)]
pub(crate) struct Kept {
    sessions: Vec<Session>,
}

/// One session's kept turns: each one's exchange, and beside it which turn
/// it is and how much of what it said is read.
struct Session {
    id: SessionId,
    exchanges: Vec<Exchange>,
    read: Vec<(TurnId, usize)>,
}

/// How many sessions and turns, never what was said.
impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("sessions", &self.sessions.len())
            .field(
                "turns",
                &self
                    .sessions
                    .iter()
                    .map(|session| session.exchanges.len())
                    .sum::<usize>(),
            )
            .finish()
    }
}

/// What keeping a list of turns changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Keeping {
    /// The sessions whose turns changed: what is drawn of them is stale.
    pub(crate) changed: Vec<SessionId>,
    /// The sessions a turn began in: a person asked there just now. A turn
    /// only streaming, or ending, is not the person working in it.
    pub(crate) begun: Vec<SessionId>,
}

impl Kept {
    /// Keeps each turn shown, reading what it said since it was last kept;
    /// a turn no session took belongs to no conversation.
    pub(crate) fn keep(&mut self, turns: &[Turn]) -> Keeping {
        let mut keeping = Keeping::default();
        for turn in turns {
            let Some(session) = &turn.session else {
                continue;
            };
            let at = self
                .sessions
                .iter()
                .position(|kept| kept.id == *session)
                .unwrap_or_else(|| {
                    self.sessions.push(Session {
                        id: session.clone(),
                        exchanges: Vec::new(),
                        read: Vec::new(),
                    });
                    self.sessions.len() - 1
                });
            let kept = &mut self.sessions[at];
            let changed = if let Some(index) = kept.read.iter().position(|(id, _)| *id == turn.id) {
                read(&mut kept.exchanges[index], &mut kept.read[index].1, turn)
            } else {
                let mut exchange = Exchange {
                    asked: asked_words(turn),
                    mark: turn.asked.iter().filter_map(mark_of).next_back(),
                    state: state_of(&turn.state),
                    ..Exchange::default()
                };
                let mut said = 0;
                read(&mut exchange, &mut said, turn);
                kept.exchanges.push(exchange);
                kept.read.push((turn.id, said));
                if !keeping.begun.contains(session) {
                    keeping.begun.push(session.clone());
                }
                true
            };
            if changed && !keeping.changed.contains(session) {
                keeping.changed.push(session.clone());
            }
        }
        keeping
    }

    /// The exchanges kept of `session`'s turns, in the order they began.
    pub(crate) fn of(&self, session: &SessionId) -> &[Exchange] {
        self.sessions
            .iter()
            .find(|kept| kept.id == *session)
            .map_or(&[], |kept| kept.exchanges.as_slice())
    }

    /// Forgets `session`'s turns: it was loaded again, and its replay now
    /// holds them.
    pub(crate) fn forget(&mut self, session: &SessionId) {
        self.sessions.retain(|kept| kept.id != *session);
    }
}

/// What `turn` said since `said`, added to its exchange, and where it now
/// is; whether anything changed.
fn read(exchange: &mut Exchange, said: &mut usize, turn: &Turn) -> bool {
    let state = state_of(&turn.state);
    let more = turn.said.len() > *said;
    if !more && exchange.state == state {
        return false;
    }
    for item in turn.said.iter().skip(*said) {
        // The prompt is the turn's `asked`; an echo of it is not the reply.
        if let Said::Update(update) = item
            && matches!(**update, SessionUpdate::UserMessageChunk(_))
        {
            continue;
        }
        if let Some(event) = event_of(item) {
            let seen = view::from_agent(&event);
            if drawn(&seen) {
                told(exchange, seen);
            }
        }
    }
    *said = turn.said.len();
    exchange.state = state;
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use agent_client_protocol_schema::v1::{ContentChunk, StopReason, ToolCall, ToolCallId};
    use srava_turn_view::{Log, TurnId};

    use super::*;

    fn user(words: &str) -> SessionUpdate {
        SessionUpdate::UserMessageChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    fn agent(words: &str) -> SessionUpdate {
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    fn thought(words: &str) -> SessionUpdate {
        SessionUpdate::AgentThoughtChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    fn tool(id: &str, title: &str) -> SessionUpdate {
        SessionUpdate::ToolCall(ToolCall::new(ToolCallId::new(id), title))
    }

    fn turn(n: u64, session: &str, asked: &str, said: &[SessionUpdate], state: TurnState) -> Turn {
        Turn {
            id: TurnId(n),
            session: Some(SessionId::new(session)),
            asked: Arc::from(vec![
                ContentBlock::from(asked),
                ContentBlock::from("Pointer at …"),
            ]),
            said: said
                .iter()
                .cloned()
                .map(|update| Said::Update(Box::new(update)))
                .collect::<Log<Said>>(),
            state,
        }
    }

    /// What keeping `turns` keeps of their session's conversation.
    fn kept(turns: &[Turn]) -> Vec<Exchange> {
        let mut kept = Kept::default();
        kept.keep(turns);
        turns
            .first()
            .and_then(|turn| turn.session.clone())
            .map(|session| kept.of(&session).to_vec())
            .unwrap_or_default()
    }

    #[test]
    fn a_replay_is_read_as_questions_each_with_its_answer() {
        let replay = [
            user("what is "),
            user("this"),
            thought("hmm"),
            tool("t1", "Read a file"),
            agent("It is "),
            agent("a city."),
            user("and that?"),
            agent("A river."),
        ];
        let all = exchanges(&replay, &[]);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].asked, "what is this", "chunks of one question join");
        assert_eq!(all[0].reply, "It is a city.", "reasoning is not the reply");
        assert_eq!(all[0].thinking, "hmm", "and is kept apart");
        assert_eq!(all[0].tools.len(), 1);
        assert_eq!(all[1].asked, "and that?");
        assert_eq!(all[1].reply, "A river.");
        assert!(all.iter().all(|e| e.state == Exchanged::Done));
    }

    #[test]
    fn a_replayed_question_is_the_words_before_its_pictures_not_the_pointer() {
        use agent_client_protocol_schema::v1::ImageContent;
        let screen = SessionUpdate::UserMessageChunk(ContentChunk::new(ContentBlock::Image(
            ImageContent::new("c2NyZWVu", "image/png"),
        )));
        let all = exchanges(
            &[
                user("tell me about this"),
                screen,
                user("Pointer at (1686, 448) in the first screen, a 3024x1964 capture."),
                agent("It is a video."),
                user("and now?"),
            ],
            &[],
        );
        assert_eq!(all[0].asked, "tell me about this");
        assert_eq!(
            all[1].asked, "and now?",
            "a chat's words are all its question"
        );
        assert_eq!(recent(&all).asked.as_deref(), Some("and now?"));
    }

    #[test]
    fn a_replay_that_begins_with_an_answer_keeps_it_under_no_question() {
        let all = exchanges(&[agent("Hello.")], &[]);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].asked, "");
        assert_eq!(all[0].reply, "Hello.");
    }

    #[test]
    fn turns_follow_the_replay_asked_by_their_words_alone() {
        let turns = [
            turn(
                1,
                "s",
                "first",
                &[agent("One.")],
                TurnState::Ended(StopReason::EndTurn),
            ),
            turn(2, "s", "second", &[agent("Tw")], TurnState::Running),
        ];
        let all = exchanges(&[user("before"), agent("Zero.")], &kept(&turns));
        assert_eq!(
            all.iter().map(|e| e.asked.as_str()).collect::<Vec<_>>(),
            ["before", "first", "second"],
            "the pointer's context is not the question"
        );
        assert_eq!(all[1].state, Exchanged::Done);
        assert_eq!(all[2].state, Exchanged::Running);
        assert_eq!(all[2].reply, "Tw");
    }

    #[test]
    fn carried_a_turn_that_did_not_answer_says_why() {
        let turns = [
            turn(1, "s", "a", &[], TurnState::Superseded),
            turn(2, "s", "b", &[], TurnState::Ended(StopReason::Refusal)),
            turn(3, "s", "c", &[], TurnState::AgentGone),
        ];
        let all = exchanges(&[], &kept(&turns));
        assert!(
            all.iter()
                .all(|e| matches!(&e.state, Exchanged::Stopped(why) if !why.is_empty())),
            "{all:?}"
        );
    }

    #[test]
    fn a_tool_call_is_one_line_under_its_latest_title() {
        use agent_client_protocol_schema::v1::{ToolCallUpdate, ToolCallUpdateFields};
        let renamed = SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            ToolCallId::new("t1"),
            ToolCallUpdateFields::new().title("Read notes.md".to_owned()),
        ));
        let all = exchanges(&[user("q"), tool("t1", "Read a file"), renamed], &[]);
        assert_eq!(all[0].tools.len(), 1);
        assert_eq!(all[0].tools[0].title, "Read notes.md");
    }

    #[test]
    fn every_turn_shown_is_kept_until_its_session_is_loaded_again() {
        let mut kept = Kept::default();
        let s = || vec![SessionId::new("s")];
        let running = turn(1, "s", "a", &[], TurnState::Running);
        assert_eq!(
            kept.keep(std::slice::from_ref(&running)),
            Keeping {
                changed: s(),
                begun: s()
            }
        );
        assert_eq!(kept.keep(&[running]), Keeping::default(), "nothing changed");
        let ended = turn(
            1,
            "s",
            "a",
            &[agent("x")],
            TurnState::Ended(StopReason::EndTurn),
        );
        let next = turn(2, "s", "b", &[], TurnState::Running);
        assert_eq!(
            kept.keep(&[ended]),
            Keeping {
                changed: s(),
                begun: Vec::new()
            },
            "a reply streaming or ending is no new work in it"
        );
        // Turn View no longer shows the first; it is still kept.
        kept.keep(&[next]);
        assert_eq!(kept.of(&SessionId::new("s")).len(), 2);
        kept.forget(&SessionId::new("s"));
        assert!(kept.of(&SessionId::new("s")).is_empty());
    }

    #[test]
    fn a_row_is_the_newest_reply_whether_it_is_still_coming_and_what_was_marked() {
        use agent_client_protocol_schema::v1::ImageContent;
        use srava_prompt_builder::{Image, MediaType, Size};

        // Built as a prompt builds it: the key has one writer.
        let cut = Image {
            bytes: b"cut".to_vec(),
            mime: MediaType::new("image/png"),
            size: Size::new(3, 1),
        };
        let marked = srava_prompt_builder::marked(&cut, 1);
        let screen = ContentBlock::Image(ImageContent::new("c2NyZWVu", "image/png"));
        let mut asked = turn(
            1,
            "s",
            "what is this",
            &[agent("A  city,\nby   the sea.")],
            TurnState::Ended(StopReason::EndTurn),
        );
        asked.asked = Arc::from(vec![ContentBlock::from("what is this"), screen, marked]);
        let row = recent(&exchanges(&[], &kept(&[asked])));
        assert_eq!(
            row.reply.as_deref(),
            Some("A city, by the sea."),
            "one line of words"
        );
        assert!(!row.running);
        assert_eq!(
            row.mark.map(|m| m.data),
            Some("Y3V0".to_owned()),
            "the cut out, not the screen"
        );

        let running = turn(2, "s", "and now?", &[], TurnState::Running);
        let row = recent(&exchanges(&[], &kept(&[running])));
        assert!(row.running);
        assert_eq!(row.reply, None);
        assert!(recent(&[]) == Recent::default());
    }

    /// What the agent said is drawn in the conversation, whether read live
    /// or replayed: its reasoning, each tool's line and how it went, and as text a plan, an
    /// image and what srava cannot name. Bookkeeping is not.
    #[test]
    fn carried_a_reply_in_its_conversation_keeps_all_the_agent_said() {
        use agent_client_protocol_schema::v1::{
            ImageContent, Plan, SessionInfoUpdate, ToolCallStatus, ToolCallUpdate,
            ToolCallUpdateFields,
        };
        use srava_turn_view::Raw;

        use crate::screens::answer::view::ToolCallState;

        let finished = SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            ToolCallId::new("t1"),
            ToolCallUpdateFields::new().status(ToolCallStatus::Completed),
        ));
        let said = [
            thought("let me look"),
            tool("t1", "Read a file"),
            finished,
            SessionUpdate::Plan(Plan::new(Vec::new())),
            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Image(
                ImageContent::new("aW1n", "image/png"),
            ))),
            SessionUpdate::SessionInfoUpdate(SessionInfoUpdate::new().title("t".to_owned())),
            agent("Done."),
        ];
        let mut live = turn(1, "s", "look", &said, TurnState::Running);
        live.said = live
            .said
            .iter()
            .cloned()
            .chain(std::iter::once(Said::Unnamed(Raw::new(
                "session/whatever",
                serde_json::json!({"x": 1}),
            ))))
            .collect();

        let replay: Vec<SessionUpdate> = std::iter::once(user("look"))
            .chain(said.iter().cloned())
            .collect();
        for (how, exchange) in [
            ("live", kept(&[live]).remove(0)),
            ("replayed", exchanges(&replay, &[]).remove(0)),
        ] {
            assert_eq!(exchange.reply, "Done.", "{how}");
            assert_eq!(exchange.thinking, "let me look", "{how}");
            assert_eq!(exchange.tools.len(), 1, "{how}");
            assert_eq!(exchange.tools[0].status, ToolCallState::Completed, "{how}");
            let unnamed = usize::from(how == "live");
            assert_eq!(
                exchange.plain.len(),
                2 + unnamed,
                "{how}: a plan, an image, and what srava cannot name"
            );
        }
    }

    /// A turn kept is read only for what it said since, and one shown again
    /// unchanged changes nothing.
    #[test]
    fn a_kept_turn_is_read_for_what_it_said_since() {
        let s = SessionId::new("s");
        let mut kept = Kept::default();
        kept.keep(&[turn(1, "s", "q", &[agent("One ")], TurnState::Running)]);
        let more = turn(
            1,
            "s",
            "q",
            &[agent("One "), agent("two.")],
            TurnState::Running,
        );
        assert_eq!(
            kept.keep(std::slice::from_ref(&more)).changed,
            std::slice::from_ref(&s)
        );
        assert_eq!(kept.of(&s)[0].reply, "One two.", "each chunk once");
        assert_eq!(kept.keep(&[more]), Keeping::default());
    }

    #[test]
    fn private_an_exchange_debugs_its_shape_never_the_words() {
        let all = exchanges(
            &[
                user("a secret question"),
                thought("a secret thought"),
                agent("a secret answer"),
            ],
            &[],
        );
        let printed = format!("{all:?}");
        assert!(!printed.contains("secret"), "{printed}");
        let printed = format!("{:?}", heading(&all, Some("a secret title".to_owned())));
        assert!(!printed.contains("secret"), "{printed}");
    }

    /// The person's first question heads it, and the agent's title is
    /// still shown beneath when it differs; with nothing asked, the
    /// agent's title heads it.
    #[test]
    fn carried_a_conversation_is_headed_by_what_was_first_asked_and_keeps_the_agents_title() {
        let asked = exchanges(&[user("what  is\nthis"), agent("A city.")], &[]);
        let agent_title = || Some("City question".to_owned());
        assert_eq!(
            heading(&asked, agent_title()),
            Heading {
                title: Some("what is this".to_owned()),
                agent: agent_title(),
            }
        );
        assert_eq!(
            heading(&asked, Some("what is this".to_owned())).agent,
            None,
            "said once"
        );
        assert_eq!(
            heading(&[], agent_title()),
            Heading {
                title: agent_title(),
                agent: None,
            }
        );
    }
    /// The row over an exchange's reasoning and tool lines names what is
    /// current while its turn runs, and counts the calls once it is over.
    #[test]
    fn carried_the_closed_row_names_the_current_call_then_counts_the_steps() {
        let mut exchange = Exchange {
            state: Exchanged::Running,
            ..Exchange::default()
        };
        assert_eq!(steps(&exchange), None, "nothing to fold, no row");
        for update in [thought("let me look"), tool("a", "Read notes.md")] {
            told(&mut exchange, view::from_update(&update));
        }
        assert_eq!(steps(&exchange).as_deref(), Some("Read notes.md"));
        told(&mut exchange, view::from_update(&thought("and then")));
        assert_eq!(steps(&exchange).as_deref(), Some("Thinking"));
        told(
            &mut exchange,
            view::from_update(&tool("b", "Run the tests")),
        );
        told(&mut exchange, view::from_update(&agent("Done.")));
        assert_eq!(
            steps(&exchange).as_deref(),
            Some("Run the tests"),
            "the reply streaming leaves the row on the last call"
        );
        exchange.state = Exchanged::Done;
        assert_eq!(steps(&exchange).as_deref(), Some("2 steps"));

        let only_thought = Exchange {
            thinking: "hmm".to_owned(),
            ..Exchange::default()
        };
        assert_eq!(steps(&only_thought).as_deref(), Some(REASONED));

        let mut untitled = Exchange {
            state: Exchanged::Running,
            ..Exchange::default()
        };
        told(&mut untitled, view::from_update(&tool("c", "")));
        assert_eq!(
            steps(&untitled).as_deref(),
            Some(ONE_STEP),
            "a call with no title is counted, never an empty row"
        );
    }
}
