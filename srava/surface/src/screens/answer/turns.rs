//! Turn View's `TurnScreen`: the answer card, fed the whole list of turns
//! on every change (`turn-view/docs/design.md` §1).
//!
//! The card itself takes what happened one thing at a time — a chunk, a
//! turn ending — so each list is read against the one before it, and only
//! what changed is told. That reading is pure
//! (`told`); `TurnCards` holds what it has seen and does the telling.
//!
//! The answer card draws one reply: the turn most recently begun. A turn
//! is told apart from the one before it in its session by its `id`.

use core::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::screens::answer::event::{AgentEvent, Unrecognised};
use crate::screens::answer::sound::{Moment, SoundSurface};
use srava_turn_view::{Said, SessionId, StopReason, Turn, TurnId, TurnScreen, TurnState};

use crate::screens::answer::wording;
use crate::screens::answer::{self, ReplyId, Told};
use crate::screens::names::SessionNames;

/// What a change to the turns comes to, for the card that draws it.
#[derive(Clone, PartialEq)]
pub enum Call {
    /// What was asked, which heads the reply that answers it.
    Heard(Option<String>),
    Answer(Told),
    /// A turn ended with an answer to read (`Moment::Answered`).
    Sound,
    /// A turn ended ordinarily, with no words for the person: only the log
    /// needs this, and only the edge writes it — a pure core logs nothing
    /// (`docs/conventions.md` §Logging).
    Ended(StopReason),
}

/// What was asked is a person's words: its length, never the words.
impl fmt::Debug for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Heard(words) => f
                .debug_tuple("Heard")
                .field(&words.as_ref().map(|w| w.chars().count()))
                .finish(),
            Self::Answer(told) => f.debug_tuple("Answer").field(told).finish(),
            Self::Sound => f.write_str("Sound"),
            Self::Ended(reason) => f.debug_tuple("Ended").field(reason).finish(),
        }
    }
}

/// Where a turn was, without what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Running,
    Superseded,
    Ended,
    Failed,
    AgentGone,
}

impl Kind {
    const fn of(state: &TurnState) -> Self {
        match state {
            TurnState::Running => Self::Running,
            TurnState::Superseded => Self::Superseded,
            TurnState::Ended(_) => Self::Ended,
            TurnState::Failed(_) => Self::Failed,
            TurnState::AgentGone => Self::AgentGone,
        }
    }
}

/// A turn as last seen: its reply, how much of what it said was told, and
/// where it was.
#[derive(Debug, Clone)]
struct SeenTurn {
    session: Option<SessionId>,
    turn: TurnId,
    reply: ReplyId,
    said: usize,
    kind: Kind,
}

/// What the card has been told so far.
#[derive(Debug, Default)]
pub struct Seen {
    turns: Vec<SeenTurn>,
    /// The reply the answer card draws.
    drawn: Option<ReplyId>,
    next: u64,
}

/// What the sessions panel is showing, as the answer card must make way for
/// it or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// Nothing: the panel is away, or only peeks.
    Nothing,
    /// The list, with no conversation open.
    List,
    /// The conversation of this session, beside the list.
    Conversation(SessionId),
}

/// Where a new reply is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// On the answer card, as always.
    Card,
    /// In the conversation already open on its session: the answer card is
    /// not raised over it, for the whole of the reply.
    Conversation,
    /// On the answer card, once the panel in front has gone: a person
    /// looking through the list is shown the answer they asked for.
    AfterClosing,
}

/// Where the reply to a turn in `session` is read, given what the sessions
/// panel shows.
pub fn route(reading: &Reading, session: Option<&SessionId>) -> Route {
    match reading {
        Reading::Nothing => Route::Card,
        Reading::Conversation(open) if Some(open) == session => Route::Conversation,
        Reading::List | Reading::Conversation(_) => Route::AfterClosing,
    }
}

/// The sessions panel, as the answer card consults it when a reply begins,
/// and while a reply is read in its conversation.
pub trait Conversing: Send + Sync {
    fn reading(&self) -> Reading;
    /// Put the panel away, so the answer card can be read.
    fn make_way(&self);
    /// Bring the panel out with `session`'s conversation open in it — the
    /// answer card's expand.
    fn read(&self, session: SessionId);
}

/// What a batch of calls comes to on the answer card.
#[derive(Debug, PartialEq)]
pub struct Delivery {
    /// What the card is told, in order.
    pub card: Vec<Call>,
    /// The session whose open conversation the reply on the card is read in
    /// instead, after this batch; `None` when the card draws it.
    pub withheld: Option<SessionId>,
    /// Whether the panel is to make way for the card.
    pub make_way: bool,
    /// What the card is not told because the reply is read in its open
    /// conversation, which draws it: the edge logs its bookkeeping, as the
    /// card would have.
    pub elsewhere: Vec<Call>,
}

/// Where each call of a batch goes, given the session whose conversation
/// the drawn reply was read in before it (`was`), what the sessions panel
/// reads now, the latest turn — the one the card draws — and its reply.
///
/// Where a reply is read is decided once, as it begins (`route`); what
/// comes before it in the batch — the end of the reply it replaces — goes
/// where that reply went. A reply read in its conversation raises nothing
/// on the card, but for the sound of its answer. Put away while it is
/// still being said, it is handed to the card whole, from its start, so a
/// person who closes the conversation mid-reply still reads it and how it
/// ended; one that ended while read there is not raised again. Handed to
/// the card while the panel is still out — the list, or another
/// conversation — the panel makes way for it, as for a new reply.
pub fn deliver(
    calls: Vec<Call>,
    was: Option<SessionId>,
    reading: &Reading,
    latest: Option<&Turn>,
    drawn: Option<ReplyId>,
) -> Delivery {
    let on_card = |call: &Call| !matches!(call, Call::Heard(_) | Call::Answer(_));
    let session = latest.and_then(|turn| turn.session.as_ref());
    if let Some(at) = calls.iter().position(|call| matches!(call, Call::Heard(_))) {
        let to = route(reading, session);
        let now = if to == Route::Conversation {
            session.cloned()
        } else {
            None
        };
        let (card, elsewhere) =
            calls
                .into_iter()
                .enumerate()
                .partition::<Vec<_>, _>(|(index, call)| {
                    let withheld = if *index < at {
                        was.is_some()
                    } else {
                        now.is_some()
                    };
                    !withheld || on_card(call)
                });
        let unindexed = |calls: Vec<(usize, Call)>| calls.into_iter().map(|(_, c)| c).collect();
        return Delivery {
            card: unindexed(card),
            withheld: now,
            make_way: to == Route::AfterClosing,
            elsewhere: unindexed(elsewhere),
        };
    }
    let Some(session) = was else {
        return Delivery {
            card: calls,
            withheld: None,
            make_way: false,
            elsewhere: Vec::new(),
        };
    };
    if *reading == Reading::Conversation(session.clone()) {
        let (card, elsewhere) = calls.into_iter().partition(on_card);
        return Delivery {
            card,
            withheld: Some(session),
            make_way: false,
            elsewhere,
        };
    }
    // Put away. Still being said, or ending now: the card takes it whole.
    let changed = calls.iter().any(|call| matches!(call, Call::Answer(_)));
    let mut card: Vec<Call> = calls
        .into_iter()
        .filter(|call| matches!(call, Call::Sound))
        .collect();
    let mut retelling = false;
    if let (Some(turn), Some(reply)) = (latest, drawn)
        && (changed || turn.state == TurnState::Running)
    {
        card.extend(retold(reply, turn));
        retelling = true;
    }
    Delivery {
        card,
        withheld: None,
        make_way: retelling && *reading != Reading::Nothing,
        elsewhere: Vec::new(),
    }
}

/// A reply told whole, from its start, as the card would have been told it
/// had it drawn the reply all along.
fn retold(reply: ReplyId, turn: &Turn) -> Vec<Call> {
    let mut calls = vec![Call::Heard(asked_words(turn))];
    answer(&mut calls, reply, turn, 0, Kind::Running);
    calls
}

/// What changed between the turns last seen and `turns`, in the order it
/// is to be told.
pub fn told(seen: &mut Seen, turns: &[Turn]) -> Vec<Call> {
    let mut calls = Vec::new();

    let latest = turns.len().checked_sub(1);
    for (index, turn) in turns.iter().enumerate() {
        let before = seen
            .turns
            .iter()
            .position(|seen_turn| seen_turn.session == turn.session);
        let now = Kind::of(&turn.state);
        let fresh = before.is_none_or(|index| seen.turns[index].turn != turn.id);
        let (from, said, reply) = match before {
            Some(index) if !fresh => {
                let old = &seen.turns[index];
                (old.kind, old.said, old.reply)
            }
            _ => {
                seen.next += 1;
                (Kind::Running, 0, ReplyId::new(seen.next))
            }
        };
        // Only the turn the answer card draws has an answer to read there.
        if now == Kind::Ended && from != Kind::Ended && Some(index) == latest {
            calls.push(Call::Sound);
        }
        if Some(index) == latest {
            if seen.drawn != Some(reply) {
                // Another reply takes the card. One still being said is over
                // for the card, and what it goes on saying must not join the
                // next.
                if let Some(old) = seen.turns.iter().find(|old| Some(old.reply) == seen.drawn)
                    && matches!(old.kind, Kind::Running | Kind::Superseded)
                {
                    calls.push(Call::Answer(Told::Abandoned(old.reply)));
                }
                seen.drawn = Some(reply);
                // The new reply is headed by what was asked.
                calls.push(Call::Heard(asked_words(turn)));
            }
            answer(&mut calls, reply, turn, said, from);
        }
        let record = SeenTurn {
            session: turn.session.clone(),
            turn: turn.id,
            reply,
            said: turn.said.len(),
            kind: now,
        };
        match before {
            Some(index) => seen.turns[index] = record,
            None => seen.turns.push(record),
        }
    }
    calls
}

/// What the answer card is told of the turn it draws: what was said since
/// `said`, then how its state moved on from `from`. Words before the end
/// they came before.
fn answer(calls: &mut Vec<Call>, reply: ReplyId, turn: &Turn, said: usize, from: Kind) {
    for item in turn.said.iter().skip(said) {
        if let Some(event) = event_of(item) {
            calls.push(Call::Answer(Told::FromAgent(Some(reply), event)));
        }
    }
    if Kind::of(&turn.state) == from {
        return;
    }
    match &turn.state {
        TurnState::Running => {}
        TurnState::Superseded => calls.push(Call::Answer(Told::Superseded(reply))),
        TurnState::Ended(reason) => {
            if let Some(words) = wording::stopped(*reason) {
                calls.push(Call::Answer(Told::FromAgent(
                    Some(reply),
                    AgentEvent::Unnamed(Unrecognised::new(words)),
                )));
            } else {
                calls.push(Call::Ended(*reason));
            }
            calls.push(Call::Answer(Told::TurnFinished(reply)));
        }
        TurnState::Failed(why) => {
            calls.push(Call::Answer(Told::FromAgent(
                Some(reply),
                AgentEvent::Unnamed(Unrecognised::new(wording::failed(why))),
            )));
            calls.push(Call::Answer(Told::TurnFinished(reply)));
        }
        TurnState::AgentGone => calls.push(Call::Answer(Told::AgentGone)),
    }
}

/// The words a turn asked, as its first text block.
fn asked_words(turn: &Turn) -> Option<String> {
    turn.asked.iter().find_map(|block| match block {
        srava_turn_view::ContentBlock::Text(text) => Some(text.text.clone()),
        _ => None,
    })
}

/// One thing said, as the answer card reads it. An implementation's own
/// message is housekeeping, which the card keeps off its face and logs. A
/// failure said is none: the turn's own state holds the same failure, and
/// the card is told it once, from there. The conversation beside the
/// sessions list reads a turn's `said` by it too.
pub(crate) fn event_of(said: &Said) -> Option<AgentEvent> {
    Some(match said {
        Said::Update(update) => AgentEvent::Named(update.clone()),
        Said::Failed(_) => return None,
        Said::Unnamed(raw) => {
            let text = Unrecognised::new(
                serde_json::json!({ "method": raw.method(), "params": raw.body() }).to_string(),
            );
            if wording::is_an_extension(raw) {
                AgentEvent::Bookkeeping(text)
            } else {
                AgentEvent::Unnamed(text)
            }
        }
    })
}

/// The answer card, as Turn View's `TurnScreen`.
pub struct TurnCards {
    answer: Arc<dyn answer::Present>,
    /// Learnt from every list shown, so a question can be put under the
    /// words its session asked.
    names: Arc<SessionNames>,
    sound: Mutex<Option<Arc<dyn SoundSurface>>>,
    seen: Mutex<Seen>,
    /// Another screen shown every list of turns, after the card: the conversation
    /// beside the sessions list, which draws every turn of a session.
    also: Mutex<Option<Arc<dyn TurnScreen>>>,
    /// The sessions panel, consulted when a reply begins (`route`).
    conversing: Mutex<Option<Arc<dyn Conversing>>>,
    /// The session whose open conversation the reply on the card is read
    /// in instead, so nothing of it raises the card (`deliver`).
    withheld: Mutex<Option<SessionId>>,
}

impl fmt::Debug for TurnCards {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TurnCards").finish_non_exhaustive()
    }
}

impl TurnCards {
    pub fn new(answer: Arc<dyn answer::Present>, names: Arc<SessionNames>) -> Self {
        Self {
            answer,
            names,
            sound: Mutex::new(None),
            seen: Mutex::new(Seen::default()),
            also: Mutex::new(None),
            conversing: Mutex::new(None),
            withheld: Mutex::new(None),
        }
    }

    /// The sessions panel, which decides where a new reply is read.
    pub fn conversing(&self, panel: Arc<dyn Conversing>) {
        *self
            .conversing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(panel);
    }

    /// Opens the conversation of the reply the card draws in the sessions
    /// panel — the card's expand. Whether it could: `false` when the card
    /// draws no reply, the reply's prompt was taken by no session, or there
    /// is no panel to read it in.
    pub fn expand(&self) -> bool {
        let session = {
            let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            seen.drawn.and_then(|drawn| {
                seen.turns
                    .iter()
                    .find(|turn| turn.reply == drawn)
                    .and_then(|turn| turn.session.clone())
            })
        };
        let panel = self
            .conversing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match (session, panel) {
            (Some(session), Some(panel)) => {
                panel.read(session);
                true
            }
            _ => false,
        }
    }

    /// Another screen to show every list of turns, after the card.
    pub fn also(&self, screen: Arc<dyn TurnScreen>) {
        *self.also.lock().unwrap_or_else(PoisonError::into_inner) = Some(screen);
    }

    /// Where a turn ending with an answer is sounded.
    pub fn sounds(&self, sound: Arc<dyn SoundSurface>) {
        *self.sound.lock().unwrap_or_else(PoisonError::into_inner) = Some(sound);
    }
}

impl TurnScreen for TurnCards {
    fn show(&self, turns: Vec<Turn>) {
        self.names.learn(&turns);
        let (calls, drawn) = {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            let calls = told(&mut seen, &turns);
            (calls, seen.drawn)
        };
        let sound = self
            .sound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let panel = self
            .conversing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let reading = panel
            .as_ref()
            .map_or(Reading::Nothing, |panel| panel.reading());
        let delivery = {
            let mut withheld = self.withheld.lock().unwrap_or_else(PoisonError::into_inner);
            let delivery = deliver(calls, withheld.take(), &reading, turns.last(), drawn);
            withheld.clone_from(&delivery.withheld);
            delivery
        };
        if let (true, Some(panel)) = (delivery.make_way, &panel) {
            panel.make_way();
        }
        // No lock held: a card may report back from inside a call.
        for call in delivery.card {
            match call {
                Call::Heard(words) => self.answer.heard(words.as_deref()),
                Call::Answer(told) => self.answer.show(&told),
                Call::Sound => {
                    if let Some(sound) = &sound {
                        sound.sound(Moment::Answered);
                    }
                }
                Call::Ended(reason) => tracing::debug!(?reason, "a turn ended"),
            }
        }
        // Read in its conversation, which draws what the agent said but its
        // bookkeeping: that reaches the log, as it would from the card.
        for call in &delivery.elsewhere {
            if let Call::Answer(told) = call
                && let Some(text) = answer::keeps_off_the_screen(told)
            {
                tracing::debug!(
                    bytes = text.len(),
                    "the agent's session bookkeeping, read in its conversation"
                );
            }
        }
        let also = self
            .also
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(also) = also {
            also.show(turns);
        }
    }
}

#[cfg(test)]
mod tests {
    use agent_client_protocol_schema::v1::{ContentBlock, ContentChunk, SessionUpdate};
    use srava_turn_view::{Log, Raw, StopReason};

    use super::*;

    fn turn(session: &str, said: &[&str], state: TurnState) -> Turn {
        let mut log = Log::default();
        for words in said {
            log = pushed(&log, words);
        }
        Turn {
            id: TurnId(0),
            session: Some(SessionId::new(session)),
            asked: Arc::from(vec![ContentBlock::from("asked")]),
            said: log,
            state,
        }
    }

    /// A turn in no session: a prompt no session could be opened for.
    fn nowhere(said: &[&str], state: TurnState) -> Turn {
        Turn {
            session: None,
            ..turn("s1", said, state)
        }
    }

    /// `Log` grows only inside Turn View; a test builds one by rebuilding.
    fn pushed(log: &Log<Said>, words: &str) -> Log<Said> {
        let mut items: Vec<Said> = log.to_vec();
        items.push(Said::Update(Box::new(chunk(words))));
        items.into_iter().collect()
    }

    fn chunk(words: &str) -> SessionUpdate {
        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(words)))
    }

    fn card(turns: Vec<Turn>) -> Vec<Turn> {
        turns
    }

    fn named(words: &str) -> AgentEvent {
        AgentEvent::Named(Box::new(chunk(words)))
    }

    fn answers(calls: &[Call]) -> Vec<Told> {
        calls
            .iter()
            .filter_map(|call| match call {
                Call::Answer(told) => Some(told.clone()),
                _ => None,
            })
            .collect()
    }

    /// The reply is headed by what was asked, as the gesture's words used to
    /// head it: Turn View holds them, and the card reads them from there.
    #[test]
    fn a_new_turn_is_headed_by_the_words_it_asked() {
        let mut seen = Seen::default();
        let calls = told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));
        assert_eq!(calls.first(), Some(&Call::Heard(Some("asked".to_owned()))));
        let again = told(
            &mut seen,
            &card(vec![turn("s1", &["x"], TurnState::Running)]),
        );
        assert!(
            !again.iter().any(|call| matches!(call, Call::Heard(_))),
            "headed twice"
        );
    }

    #[test]
    fn attribution_a_card_draws_the_latest_turn_as_one_reply() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));

        let calls = told(
            &mut seen,
            &card(vec![turn("s1", &["one", "two"], TurnState::Running)]),
        );
        let more = told(
            &mut seen,
            &card(vec![turn(
                "s1",
                &["one", "two", "three"],
                TurnState::Running,
            )]),
        );

        let first = ReplyId::new(1);
        assert_eq!(
            answers(&calls),
            vec![
                Told::FromAgent(Some(first), named("one")),
                Told::FromAgent(Some(first), named("two"))
            ]
        );
        assert_eq!(
            answers(&more),
            vec![Told::FromAgent(Some(first), named("three"))],
            "what was told once was told again"
        );
    }

    #[test]
    fn attribution_the_words_come_before_the_end_they_came_before() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));

        let calls = told(
            &mut seen,
            &card(vec![turn(
                "s1",
                &["done"],
                TurnState::Ended(StopReason::EndTurn),
            )]),
        );

        let reply = ReplyId::new(1);
        assert_eq!(
            answers(&calls),
            vec![
                Told::FromAgent(Some(reply), named("done")),
                Told::TurnFinished(reply)
            ]
        );
    }

    #[test]
    fn attribution_a_new_turn_in_the_session_is_a_new_reply_and_the_old_tail_is_abandoned() {
        let mut seen = Seen::default();
        told(
            &mut seen,
            &card(vec![turn("s1", &["old"], TurnState::Running)]),
        );
        let superseded = told(
            &mut seen,
            &card(vec![turn("s1", &["old", "tail"], TurnState::Superseded)]),
        );

        let mut later = turn("s1", &[], TurnState::Running);
        later.id = TurnId(1);
        let next = told(&mut seen, &card(vec![later]));
        let mut later = turn("s1", &["new"], TurnState::Running);
        later.id = TurnId(1);
        let words = told(&mut seen, &card(vec![later]));

        let (old, new) = (ReplyId::new(1), ReplyId::new(2));
        assert_eq!(
            answers(&superseded),
            vec![
                Told::FromAgent(Some(old), named("tail")),
                Told::Superseded(old)
            ]
        );
        assert_eq!(answers(&next), vec![Told::Abandoned(old)]);
        assert_eq!(
            answers(&words),
            vec![Told::FromAgent(Some(new), named("new"))]
        );
    }

    /// A turn that never ran — a prompt the agent stopped before sending —
    /// follows a superseded one in the same session: it is a new reply,
    /// headed by its own words, and the old one is abandoned.
    #[test]
    fn attribution_a_turn_with_a_new_id_is_a_new_reply_even_when_it_never_ran() {
        let mut seen = Seen::default();
        told(
            &mut seen,
            &card(vec![turn("s1", &["old"], TurnState::Running)]),
        );
        told(
            &mut seen,
            &card(vec![turn("s1", &["old"], TurnState::Superseded)]),
        );
        let mut failed = turn(
            "s1",
            &[],
            TurnState::Failed(srava_turn_view::Failure::Unreadable),
        );
        failed.id = TurnId(1);
        failed.asked = Arc::from(vec![ContentBlock::from("waiting")]);

        let calls = told(&mut seen, &card(vec![failed]));

        let (old, new) = (ReplyId::new(1), ReplyId::new(2));
        assert_eq!(
            calls.get(1),
            Some(&Call::Heard(Some("waiting".to_owned()))),
            "{calls:?}"
        );
        assert_eq!(answers(&calls).first(), Some(&Told::Abandoned(old)));
        assert_eq!(answers(&calls).last(), Some(&Told::TurnFinished(new)));
    }

    /// A failure the turn said is the same failure its state holds: the card
    /// is told it once, in words, never twice.
    #[test]
    fn carried_a_refused_turn_is_worded_once() {
        let why = srava_turn_view::Failure::Unreadable;
        let mut failed = turn("s1", &[], TurnState::Failed(why.clone()));
        failed.said = [Said::Failed(why.clone())].into_iter().collect();

        let calls = told(&mut Seen::default(), &card(vec![failed]));

        let worded = Told::FromAgent(
            Some(ReplyId::new(1)),
            AgentEvent::Unnamed(Unrecognised::new(wording::failed(&why))),
        );
        let told_it = answers(&calls).iter().filter(|t| **t == worded).count();
        assert_eq!(told_it, 1, "{calls:?}");
    }

    #[test]
    fn carried_a_prompt_no_session_took_is_drawn_as_a_failed_reply_that_says_why() {
        let mut seen = Seen::default();
        told(
            &mut seen,
            &card(vec![turn("s1", &[], TurnState::Ended(StopReason::EndTurn))]),
        );
        let mut failed = nowhere(
            &[],
            TurnState::Failed(srava_turn_view::Failure::Unopened(
                srava_turn_view::Unopened::AgentGone,
            )),
        );
        failed.id = TurnId(1);

        let calls = told(
            &mut seen,
            &card(vec![
                turn("s1", &[], TurnState::Ended(StopReason::EndTurn)),
                failed,
            ]),
        );

        let reply = ReplyId::new(2);
        assert_eq!(calls.first(), Some(&Call::Heard(Some("asked".to_owned()))));
        assert!(!calls.contains(&Call::Sound), "a failure sounded an answer");
        assert!(matches!(
            answers(&calls).as_slice(),
            [Told::FromAgent(Some(r), AgentEvent::Unnamed(_)), Told::TurnFinished(f)]
                if *r == reply && *f == reply
        ));
    }

    #[test]
    fn attribution_two_prompts_no_session_took_are_two_replies() {
        let mut seen = Seen::default();
        let gone = || {
            TurnState::Failed(srava_turn_view::Failure::Unopened(
                srava_turn_view::Unopened::AgentGone,
            ))
        };
        let mut first = nowhere(&[], gone());
        first.id = TurnId(1);
        told(&mut seen, &card(vec![first]));
        let mut second = nowhere(&[], gone());
        second.id = TurnId(2);
        second.asked = Arc::from(vec![ContentBlock::from("asked again")]);

        let calls = told(&mut seen, &card(vec![second]));

        assert_eq!(
            calls.first(),
            Some(&Call::Heard(Some("asked again".to_owned()))),
            "the second was run into the first, or headed by other words: {calls:?}"
        );
    }

    #[test]
    fn attribution_a_turn_in_another_session_is_not_drawn_under_the_latest() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));
        told(
            &mut seen,
            &card(vec![
                turn("s1", &[], TurnState::Running),
                turn("s2", &[], TurnState::Running),
            ]),
        );

        let calls = told(
            &mut seen,
            &card(vec![
                turn("s1", &["for the first"], TurnState::Running),
                turn("s2", &[], TurnState::Running),
            ]),
        );

        assert!(
            answers(&calls).is_empty(),
            "the first session's words were drawn under the second's question"
        );
    }

    /// An ordinary end is only for the log, and `told` — the pure core — is
    /// not what writes it: it reports the reason as data, for the edge
    /// (`TurnCards::show`) to log.
    #[test]
    fn carried_an_ordinary_end_is_reported_as_data_for_the_edge_to_log() {
        let mut seen = Seen::default();
        let calls = told(
            &mut seen,
            &card(vec![turn("s1", &[], TurnState::Ended(StopReason::EndTurn))]),
        );
        assert!(
            calls.contains(&Call::Ended(StopReason::EndTurn)),
            "{calls:?}"
        );
    }

    #[test]
    fn carried_a_worded_stop_reaches_the_card_before_it_finishes() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));

        let calls = told(
            &mut seen,
            &card(vec![turn("s1", &[], TurnState::Ended(StopReason::Refusal))]),
        );

        let reply = ReplyId::new(1);
        assert!(matches!(
            answers(&calls).as_slice(),
            [Told::FromAgent(Some(r), AgentEvent::Unnamed(_)), Told::TurnFinished(f)]
                if *r == reply && *f == reply
        ));
    }

    #[test]
    fn carried_an_extensions_message_is_housekeeping_and_the_rest_is_unnamed() {
        assert!(matches!(
            event_of(&Said::Unnamed(Raw::new(
                "_auth/status_update",
                serde_json::json!({})
            ))),
            Some(AgentEvent::Bookkeeping(_))
        ));
        assert!(matches!(
            event_of(&Said::Unnamed(Raw::new(
                "session/update",
                serde_json::json!({})
            ))),
            Some(AgentEvent::Unnamed(_))
        ));
    }

    #[test]
    fn a_turn_that_ends_sounds_answered_once() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));
        let ended = card(vec![turn("s1", &[], TurnState::Ended(StopReason::EndTurn))]);

        let first = told(&mut seen, &ended);
        let again = told(&mut seen, &ended);

        assert_eq!(first.iter().filter(|c| **c == Call::Sound).count(), 1);
        assert!(!again.contains(&Call::Sound));
    }

    /// A turn not on the answer card has no answer to read there, so its
    /// end sounds nothing.
    #[test]
    fn a_turn_not_drawn_sounds_no_answer_when_it_ends() {
        let mut seen = Seen::default();
        told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));
        told(
            &mut seen,
            &card(vec![
                turn("s1", &[], TurnState::Running),
                turn("s2", &[], TurnState::Running),
            ]),
        );

        let calls = told(
            &mut seen,
            &card(vec![
                turn("s1", &[], TurnState::Ended(StopReason::EndTurn)),
                turn("s2", &[], TurnState::Running),
            ]),
        );

        assert!(!calls.contains(&Call::Sound), "an undrawn turn sounded");
    }

    #[test]
    fn a_superseded_or_failed_turn_or_a_gone_agent_sounds_no_answer() {
        for state in [
            TurnState::Superseded,
            TurnState::Failed(srava_turn_view::Failure::Unreadable),
            TurnState::Failed(srava_turn_view::Failure::AgentStopped),
            TurnState::AgentGone,
        ] {
            let mut seen = Seen::default();
            told(&mut seen, &card(vec![turn("s1", &[], TurnState::Running)]));
            let calls = told(&mut seen, &card(vec![turn("s1", &[], state.clone())]));
            assert!(!calls.contains(&Call::Sound), "{state:?} sounded an answer");
        }
    }

    /// The turns shown are what names a session for its questions: Turn
    /// View shows the turns before the questions they cause.
    #[test]
    fn consent_the_turns_shown_name_the_sessions_that_ask() {
        struct Nowhere;
        impl answer::Present for Nowhere {
            fn show(&self, _: &Told) {}
            fn heard(&self, _: Option<&str>) {}
        }
        let names = Arc::new(SessionNames::default());
        let cards = TurnCards::new(Arc::new(Nowhere), Arc::clone(&names));
        let mut asked = turn("s2", &[], TurnState::Running);
        asked.asked = Arc::from(vec![ContentBlock::from("why is it slow")]);

        TurnScreen::show(&cards, vec![asked]);

        assert_eq!(names.name(&SessionId::new("s2")), "why is it slow");
    }

    #[test]
    fn a_reply_in_the_open_conversation_is_read_there_and_any_other_makes_way() {
        let s = |id: &str| SessionId::new(id);
        assert_eq!(route(&Reading::Nothing, Some(&s("a"))), Route::Card);
        assert_eq!(
            route(&Reading::Conversation(s("a")), Some(&s("a"))),
            Route::Conversation
        );
        assert_eq!(
            route(&Reading::Conversation(s("a")), Some(&s("b"))),
            Route::AfterClosing,
            "another session's reply"
        );
        assert_eq!(route(&Reading::List, Some(&s("a"))), Route::AfterClosing);
        assert_eq!(route(&Reading::List, None), Route::AfterClosing);
    }

    #[test]
    fn a_reply_read_in_its_conversation_never_raises_the_card() {
        struct Open(Mutex<u32>);
        impl Conversing for Open {
            fn reading(&self) -> Reading {
                Reading::Conversation(SessionId::new("s"))
            }
            fn make_way(&self) {
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            }
            fn read(&self, _: SessionId) {}
        }
        #[derive(Default)]
        struct Card(Mutex<u32>);
        impl answer::Present for Card {
            fn show(&self, _: &Told) {
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            }
            fn heard(&self, _: Option<&str>) {
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            }
        }
        let card = Arc::new(Card::default());
        let cards = TurnCards::new(card.clone(), Arc::new(SessionNames::default()));
        let panel = Arc::new(Open(Mutex::new(0)));
        cards.conversing(panel.clone());
        let count = |m: &Mutex<u32>| *m.lock().unwrap_or_else(PoisonError::into_inner);

        cards.show(vec![turn("s", &["hello"], TurnState::Running)]);
        cards.show(vec![turn(
            "s",
            &["hello", " there"],
            TurnState::Ended(StopReason::EndTurn),
        )]);
        assert_eq!(count(&card.0), 0, "the card was raised");
        assert_eq!(count(&panel.0), 0, "the panel was put away");

        // Another session's reply: the panel makes way and the card is drawn.
        cards.show(vec![turn("t", &["elsewhere"], TurnState::Running)]);
        assert_eq!(count(&panel.0), 1);
        assert!(count(&card.0) > 0);
    }

    /// The card's expand opens the conversation of the reply it draws — that
    /// reply's session, never another's — and does nothing for a reply no
    /// session took.
    #[test]
    fn expanding_the_card_opens_the_drawn_replys_conversation() {
        #[derive(Default)]
        struct Panel(Mutex<Vec<SessionId>>);
        impl Conversing for Panel {
            fn reading(&self) -> Reading {
                Reading::Nothing
            }
            fn make_way(&self) {}
            fn read(&self, session: SessionId) {
                self.0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(session);
            }
        }
        struct Card;
        impl answer::Present for Card {
            fn show(&self, _: &Told) {}
            fn heard(&self, _: Option<&str>) {}
        }
        let cards = TurnCards::new(Arc::new(Card), Arc::new(SessionNames::default()));
        let panel = Arc::new(Panel::default());
        cards.conversing(panel.clone());
        let read = || {
            panel
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        };

        assert!(!cards.expand(), "no reply is drawn yet");
        cards.show(vec![turn(
            "s",
            &["hello"],
            TurnState::Ended(StopReason::EndTurn),
        )]);
        assert!(cards.expand());
        assert_eq!(read(), [SessionId::new("s")]);

        let mut failed = nowhere(
            &[],
            TurnState::Failed(srava_turn_view::Failure::Unopened(
                srava_turn_view::Unopened::AgentGone,
            )),
        );
        failed.id = TurnId(1);
        cards.show(vec![
            turn("s", &["hello"], TurnState::Ended(StopReason::EndTurn)),
            failed,
        ]);
        assert!(
            !cards.expand(),
            "a reply no session took has no conversation"
        );
        assert_eq!(read().len(), 1);
    }

    fn in_turn(session: &str, id: u64, said: &[&str], state: TurnState) -> Turn {
        Turn {
            id: TurnId(id),
            ..turn(session, said, state)
        }
    }

    fn told_to_card(delivery: &Delivery) -> Vec<Told> {
        answers(&delivery.card)
    }

    /// The reply on the card goes on being said as the next is read in its
    /// conversation: the card is still told it is over, and nothing of the
    /// next.
    #[test]
    fn attribution_a_card_reply_replaced_by_one_read_in_its_conversation_is_abandoned_on_the_card()
    {
        let mut seen = Seen::default();
        told(&mut seen, &[in_turn("a", 1, &["old"], TurnState::Running)]);
        let batch = [
            in_turn("a", 1, &["old"], TurnState::Running),
            in_turn("b", 2, &["new"], TurnState::Running),
        ];
        let calls = told(&mut seen, &batch);

        let delivery = deliver(
            calls,
            None,
            &Reading::Conversation(SessionId::new("b")),
            batch.last(),
            seen.drawn,
        );

        assert_eq!(told_to_card(&delivery), [Told::Abandoned(ReplyId::new(1))]);
        assert!(
            !delivery
                .card
                .iter()
                .any(|call| matches!(call, Call::Heard(_))),
            "{:?}",
            delivery.card
        );
        assert_eq!(delivery.withheld, Some(SessionId::new("b")));
    }

    /// A reply read in its conversation never reached the card, so the card
    /// is not told it is over when the next reply takes the card.
    #[test]
    fn attribution_a_reply_read_in_its_conversation_is_not_abandoned_on_a_card_that_never_drew_it()
    {
        let mut seen = Seen::default();
        told(&mut seen, &[in_turn("a", 1, &["old"], TurnState::Running)]);
        let batch = [
            in_turn("a", 1, &["old"], TurnState::Running),
            in_turn("b", 2, &["new"], TurnState::Running),
        ];
        let calls = told(&mut seen, &batch);

        let delivery = deliver(
            calls,
            Some(SessionId::new("a")),
            &Reading::List,
            batch.last(),
            seen.drawn,
        );

        assert_eq!(
            told_to_card(&delivery),
            [Told::FromAgent(Some(ReplyId::new(2)), named("new"))]
        );
        assert!(delivery.make_way);
        assert_eq!(delivery.withheld, None);
    }

    /// A reply read in its conversation, put away while still being said,
    /// is told to the card whole, from its start; one that ended while read
    /// there is not raised again.
    #[test]
    fn carried_a_reply_whose_conversation_is_put_away_mid_reply_reaches_the_card_whole() {
        let a = || Some(SessionId::new("a"));
        let mut seen = Seen::default();
        told(&mut seen, &[in_turn("a", 1, &["one"], TurnState::Running)]);
        let batch = [in_turn("a", 1, &["one", "two"], TurnState::Running)];
        let calls = told(&mut seen, &batch);

        let still = deliver(
            calls.clone(),
            a(),
            &Reading::Conversation(SessionId::new("a")),
            batch.last(),
            seen.drawn,
        );
        assert!(told_to_card(&still).is_empty(), "read in its conversation");
        assert_eq!(still.withheld, a());

        let put_away = deliver(calls, a(), &Reading::Nothing, batch.last(), seen.drawn);
        let reply = Some(ReplyId::new(1));
        assert_eq!(
            put_away.card.first(),
            Some(&Call::Heard(Some("asked".to_owned())))
        );
        assert_eq!(
            told_to_card(&put_away),
            [
                Told::FromAgent(reply, named("one")),
                Told::FromAgent(reply, named("two"))
            ]
        );
        assert_eq!(put_away.withheld, None, "the card draws the rest");

        let ended = [in_turn(
            "a",
            1,
            &["one"],
            TurnState::Ended(StopReason::EndTurn),
        )];
        let later = deliver(Vec::new(), a(), &Reading::Nothing, ended.last(), seen.drawn);
        assert!(later.card.is_empty(), "read already: {:?}", later.card);
        assert_eq!(later.withheld, None);
    }

    /// A reply handed to the card while the panel is still out — its
    /// conversation swapped for another, or for the list — has the panel
    /// make way, so the card is not drawn over it; one handed over with the
    /// panel away has nothing to make way for, and what is read in its
    /// conversation never raises it.
    #[test]
    fn carried_a_reply_handed_to_the_card_over_an_open_panel_makes_way() {
        let a = || Some(SessionId::new("a"));
        let mut seen = Seen::default();
        told(&mut seen, &[in_turn("a", 1, &["one"], TurnState::Running)]);
        let batch = [in_turn("a", 1, &["one", "two"], TurnState::Running)];
        let calls = told(&mut seen, &batch);
        let delivered =
            |reading: Reading| deliver(calls.clone(), a(), &reading, batch.last(), seen.drawn);

        for reading in [Reading::List, Reading::Conversation(SessionId::new("b"))] {
            let other = delivered(reading.clone());
            assert!(!other.card.is_empty(), "{reading:?}");
            assert!(other.make_way, "{reading:?}");
        }
        assert!(!delivered(Reading::Nothing).make_way);
        let read = delivered(Reading::Conversation(SessionId::new("a")));
        assert!(!read.make_way);
        assert_eq!(
            read.elsewhere.len(),
            1,
            "what the conversation draws instead"
        );
    }

    /// A reply that ends, or fails, after its conversation was put away
    /// reaches the card whole, with how it ended.
    #[test]
    fn carried_a_reply_that_fails_after_its_conversation_was_put_away_is_worded_on_the_card() {
        let mut seen = Seen::default();
        told(&mut seen, &[in_turn("a", 1, &["one"], TurnState::Running)]);
        let failed = TurnState::Failed(srava_turn_view::Failure::AgentStopped);
        let batch = [in_turn("a", 1, &["one"], failed)];
        let calls = told(&mut seen, &batch);

        let delivery = deliver(
            calls,
            Some(SessionId::new("a")),
            &Reading::Nothing,
            batch.last(),
            seen.drawn,
        );

        assert_eq!(
            told_to_card(&delivery).last(),
            Some(&Told::TurnFinished(ReplyId::new(1)))
        );
        assert!(
            told_to_card(&delivery)
                .iter()
                .any(|told| matches!(told, Told::FromAgent(_, AgentEvent::Unnamed(_)))),
            "{:?}",
            delivery.card
        );
    }
}
