//! The sessions panel's pure rules: how it is pulled down from under the
//! notch, what each row of its list reads, and where the session a
//! conversation is open on stands.

pub(crate) mod conversation;

use core::fmt;
use std::sync::Arc;

use srava_session_manager::{
    Action, Listing, Open, Panel, SessionId, SessionInfo, SessionInfoUpdate, SessionUpdate,
};

use self::conversation::{Mark, Recent};

/// Where the panel is, as a person pulls it down from under the notch.
///
/// Two ways in: the pointer brought to the notch peeks it, and a click there
/// (or the menu bar's `Sessions…`) opens it. A peek is only a glimpse: it
/// takes neither the keyboard nor a click, and the pointer leaving puts it
/// away again. Open, it stays until a person puts it down: its close button,
/// Escape, the menu bar item, or a click anywhere outside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Pull {
    #[default]
    Away,
    /// Its lip showing under the notch.
    Peeking,
    Open,
}

/// What a change of `Pull` asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    /// From away to its lip under the notch.
    Peek,
    /// From its lip back up, out of sight.
    Withdraw,
    /// From its lip the rest of the way down, taking the keyboard.
    Settle,
    /// From away straight to rest, taking the keyboard.
    Show,
    /// Down: put away, handing the keyboard back.
    Hide,
}

impl Step {
    /// What Session Manager is sent: the screen asks for the list each time
    /// it comes out from away, so the listing is never older than the last
    /// look (`session-manager/docs/design.md` §1). A peek counts — it is
    /// the list a click will open.
    pub(crate) const fn sent(self) -> Option<Action> {
        match self {
            Self::Peek | Self::Show => Some(Action::List),
            Self::Nothing | Self::Withdraw | Self::Settle | Self::Hide => None,
        }
    }
}

impl Pull {
    /// The pointer is, or is no longer, at the notch.
    pub(crate) fn pointer(&mut self, near: bool) -> Step {
        match (*self, near) {
            (Self::Away, true) => {
                *self = Self::Peeking;
                Step::Peek
            }
            (Self::Peeking, false) => {
                *self = Self::Away;
                Step::Withdraw
            }
            _ => Step::Nothing,
        }
    }

    /// A click in another application, at the notch or not. Only a click
    /// where the peek is opens it; open, any such click puts it down, as a
    /// click outside a popover does.
    pub(crate) fn clicked(&mut self, near: bool) -> Step {
        match (*self, near) {
            (Self::Peeking, true) => {
                *self = Self::Open;
                Step::Settle
            }
            (Self::Open, _) => {
                *self = Self::Away;
                Step::Hide
            }
            _ => Step::Nothing,
        }
    }

    /// The menu bar's `Sessions…`: open, or down if open.
    pub(crate) fn toggled(&mut self) -> Step {
        match *self {
            Self::Away => {
                *self = Self::Open;
                Step::Show
            }
            Self::Peeking => {
                *self = Self::Open;
                Step::Settle
            }
            Self::Open => {
                *self = Self::Away;
                Step::Hide
            }
        }
    }

    /// Brought out for a conversation — the answer card's expand: open from
    /// wherever it is, and left open if it already is.
    pub(crate) fn opened(&mut self) -> Step {
        match *self {
            Self::Away => {
                *self = Self::Open;
                Step::Show
            }
            Self::Peeking => {
                *self = Self::Open;
                Step::Settle
            }
            Self::Open => Step::Nothing,
        }
    }

    /// A person put the panel down: its close button, or Escape.
    pub(crate) fn closed(&mut self) -> Step {
        let was = std::mem::take(self);
        match was {
            Self::Away => Step::Nothing,
            Self::Peeking => Step::Withdraw,
            Self::Open => Step::Hide,
        }
    }

    /// Whether the panel is out far enough to hold the keyboard.
    pub(crate) fn is_open(self) -> bool {
        self == Self::Open
    }
}

/// What bounds the panel's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Extent {
    /// Its handle under the notch, whatever the page measured.
    Handle,
    /// The list alone.
    List,
    /// The list with a conversation beside it: wider, and taller.
    Conversation,
}

/// What bounds the window, from how far the panel is pulled and whether a
/// conversation is open beside the list.
pub(crate) const fn extent(pull: Pull, viewing: bool) -> Extent {
    match (pull, viewing) {
        (Pull::Peeking, _) => Extent::Handle,
        (Pull::Away | Pull::Open, true) => Extent::Conversation,
        (Pull::Away | Pull::Open, false) => Extent::List,
    }
}

/// Where the session a conversation is open on stands, as the panel says:
/// read from what Session Manager holds of that session, never from a
/// refusal or a request that may be about another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    /// The agent holds it open: its conversation is drawn, and written to.
    Open,
    /// Its `session/load` is out, and the replay has not come.
    Loading,
    /// Neither: its load was refused, the agent closed it, or a load just
    /// asked for has not reached Session Manager yet.
    Closed,
}

pub(crate) fn standing(panel: &Panel, id: &SessionId) -> Standing {
    if panel.open.iter().any(|open| open.id == *id) {
        Standing::Open
    } else if panel.loading.contains(id) {
        Standing::Loading
    } else {
        Standing::Closed
    }
}

/// What a conversation's field says where words go, by where its session
/// stands.
pub(crate) const fn placeholder(standing: Standing) -> &'static str {
    match standing {
        Standing::Open => "Write to this session",
        Standing::Loading => "Opening this session…",
        Standing::Closed => "This session isn't open",
    }
}

/// Said in a conversation whose session is neither open nor loading.
pub(crate) const CLOSED: &str = "This session isn't open. Pick it in the list to load it.";

/// A row's title when nothing else names it.
pub(crate) const UNNAMED: &str = "New conversation";

/// When a row whose reply is still coming was worked in, with no time
/// known.
pub(crate) const NOW: &str = "Now";

/// In place of a reply still coming.
pub(crate) const IN_PROGRESS: &str =
    "This task is in progress. Its answer will show here when it is done.";

/// One row of the list: a session, open or listed, as a person reads it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// Never drawn: an identifier is the agent's to choose and is not a name.
    pub(crate) id: SessionId,
    /// What the person last asked in it, when srava has seen it — a person
    /// names a conversation by their own words, and the agent's title may
    /// be made of more — else the agent's title, else where it works, else
    /// `UNNAMED`.
    pub(crate) title: String,
    /// Where it works, unless that already names the row.
    pub(crate) cwd: Option<String>,
    pub(crate) at: Option<At>,
    /// Whether srava holds it open: picking it chooses it rather than
    /// loading it again.
    pub(crate) open: bool,
    pub(crate) current: bool,
    /// How the newest reply begins, on one line.
    pub(crate) reply: Option<String>,
    /// Said in place of the reply while it is still coming.
    pub(crate) running: Option<&'static str>,
    /// The region last drawn over, cut out.
    pub(crate) mark: Option<Mark>,
}

/// Whether each is there, never the words.
impl fmt::Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Row")
            .field("id", &self.id)
            .field("cwd", &self.cwd.is_some())
            .field("at", &self.at)
            .field("open", &self.open)
            .field("current", &self.current)
            .field("reply", &self.reply.is_some())
            .field("running", &self.running.is_some())
            .field("marked", &self.mark.is_some())
            .finish_non_exhaustive()
    }
}

/// When a row was last worked in. Worked in this run is newer than what the
/// agent last said.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum At {
    /// When srava saw a person work in it this run, in milliseconds since
    /// the Unix epoch: the page spells it in the person's locale.
    Instant(u64),
    /// The agent's `updated_at`, as it spelled it: the page reads it as a
    /// date when it is one, and shows it as spelled when not.
    Agent(String),
    /// Words decided here.
    Words(&'static str),
}

/// The kind, never the agent's spelling.
impl fmt::Debug for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instant(at) => f.debug_tuple("Instant").field(at).finish(),
            Self::Agent(_) => f.write_str("Agent(..)"),
            Self::Words(words) => f.debug_tuple("Words").field(words).finish(),
        }
    }
}

/// Every row the list draws, in the order it draws them (`ordered`): the
/// sessions srava holds open that the listing does not name yet, then the
/// listing, each once. `recent` is what srava has seen of each session's
/// newest exchange.
pub(crate) fn rows(
    panel: &Panel,
    recent: &dyn Fn(&SessionId) -> Recent,
    touched: &Touched,
) -> Vec<Row> {
    let listed: &[SessionInfo] = match &panel.listing {
        Listing::Listed(sessions, _) => sessions,
        Listing::Unasked | Listing::Failed(_) => &[],
    };
    let listed_title = |id: &SessionId| {
        listed
            .iter()
            .find(|session| session.session_id == *id)
            .and_then(|session| session.title.clone())
    };
    // The agent's title: what it last said of an open session, or the
    // listing's when it said nothing; cleared is cleared.
    let agent_title = |id: &SessionId| match panel.open.iter().find(|open| open.id == *id) {
        Some(open) => match titled(&open.info) {
            Titled::Named(title) => Some(title),
            Titled::Cleared => None,
            Titled::Unsaid => listed_title(id),
        },
        None => listed_title(id),
    };
    let unlisted = panel
        .open
        .iter()
        .filter(|open| !listed.iter().any(|session| session.session_id == open.id))
        .map(|open| (open.id.clone(), None, None));
    let candidates: Vec<(SessionId, Option<String>, Option<String>)> = unlisted
        .chain(listed.iter().map(|session| {
            (
                session.session_id.clone(),
                Some(session.cwd.display().to_string()),
                session.updated_at.clone(),
            )
        }))
        .collect();
    let ids: Vec<SessionId> = candidates.iter().map(|(id, ..)| id.clone()).collect();
    ordered(&ids, touched)
        .into_iter()
        .filter_map(|id| candidates.iter().find(|(candidate, ..)| *candidate == id))
        .map(|(id, cwd, updated)| {
            let seen = recent(id);
            let title = seen
                .asked
                .clone()
                .or_else(|| agent_title(id))
                .or_else(|| cwd.clone())
                .unwrap_or_else(|| UNNAMED.to_owned());
            let at = touched
                .at(id)
                .map(At::Instant)
                .or_else(|| updated.clone().map(At::Agent))
                .or_else(|| seen.running.then_some(At::Words(NOW)));
            Row {
                cwd: cwd.clone().filter(|cwd| *cwd != title),
                title,
                at,
                open: panel.open.iter().any(|open| open.id == *id),
                current: panel.current.as_ref() == Some(id),
                reply: seen.reply,
                running: seen.running.then_some(IN_PROGRESS),
                mark: seen.mark,
                id: id.clone(),
            }
        })
        .collect()
}

/// Each open session's replay as last seen.
#[derive(Default)]
pub(crate) struct Replays(Vec<(SessionId, Arc<[SessionUpdate]>)>);

/// How many, never what the agent replayed.
impl fmt::Debug for Replays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Replays").field(&self.0.len()).finish()
    }
}

/// What a new panel says of the open sessions' conversations.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reloaded {
    /// Loaded, or loaded again: the replay now holds the turns kept for
    /// each, and what was drawn of it is stale.
    pub(crate) replayed: Vec<SessionId>,
    /// First seen with nothing replayed, and not a session the person
    /// picked to load: started just now — `New`, or opened for a prompt —
    /// which is working in it.
    pub(crate) started: Vec<SessionId>,
}

impl Replays {
    /// Reads `open` against the replays last seen. `picked` is the session
    /// whose conversation a person opened: one loaded with nothing to
    /// replay was not started.
    pub(crate) fn reloaded(&mut self, open: &[Open], picked: Option<&SessionId>) -> Reloaded {
        let mut reloaded = Reloaded::default();
        for session in open {
            match self.0.iter_mut().find(|(id, _)| *id == session.id) {
                Some((_, replay)) if Arc::ptr_eq(replay, &session.replay) => {}
                Some((_, replay)) => {
                    *replay = Arc::clone(&session.replay);
                    reloaded.replayed.push(session.id.clone());
                }
                None => {
                    if !session.replay.is_empty() {
                        reloaded.replayed.push(session.id.clone());
                    } else if picked != Some(&session.id) {
                        reloaded.started.push(session.id.clone());
                    }
                    self.0
                        .push((session.id.clone(), Arc::clone(&session.replay)));
                }
            }
        }
        self.0
            .retain(|(id, _)| open.iter().any(|session| session.id == *id));
        reloaded
    }
}

/// When srava last saw a person work in each session this run — started
/// it, or asked in it — in milliseconds since the Unix epoch.
#[derive(Debug, Default)]
pub(crate) struct Touched(Vec<(SessionId, u64)>);

impl Touched {
    pub(crate) fn touch(&mut self, session: &SessionId, at: u64) {
        match self.0.iter_mut().find(|(id, _)| id == session) {
            Some((_, was)) => *was = (*was).max(at),
            None => self.0.push((session.clone(), at)),
        }
    }

    pub(crate) fn at(&self, session: &SessionId) -> Option<u64> {
        self.0
            .iter()
            .find(|(id, _)| id == session)
            .map(|(_, at)| *at)
    }
}

/// The order the list draws sessions in: the latest worked in first. What a
/// person touched this run is newer than anything they did not, so those
/// lead, newest first; the rest keep the order they came in — the agent's
/// listing, newest first — after the sessions opened since it was asked for.
/// Each session once.
pub(crate) fn ordered(sessions: &[SessionId], touched: &Touched) -> Vec<SessionId> {
    let mut unique: Vec<SessionId> = Vec::new();
    for id in sessions {
        if !unique.contains(id) {
            unique.push(id.clone());
        }
    }
    // Stable: equal keys keep the order they came in.
    unique.sort_by_key(|id| std::cmp::Reverse(touched.at(id)));
    unique
}

/// The title the agent last gave a session, from what it has said of it:
/// unsaid falls back to the listing elsewhere (`SessionsPanel::of`);
/// cleared does not.
pub(crate) enum Titled {
    Unsaid,
    Cleared,
    Named(String),
}

/// The kind, never the title: the agent's text.
impl fmt::Debug for Titled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsaid => f.write_str("Unsaid"),
            Self::Cleared => f.write_str("Cleared"),
            Self::Named(_) => f.write_str("Named(..)"),
        }
    }
}

/// The title the agent last gave a session, from what it has said of it: an
/// update that leaves it out changes nothing, and one that clears it
/// clears it.
pub(crate) fn titled(info: &SessionInfoUpdate) -> Titled {
    if info.title.is_undefined() {
        Titled::Unsaid
    } else if let Some(title) = info.title.value() {
        Titled::Named(title.clone())
    } else {
        Titled::Cleared
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_showing_asks_for_the_list() {
        let mut pull = Pull::default();
        assert_eq!(pull.toggled().sent(), Some(Action::List));
        assert_eq!(pull.toggled().sent(), None, "put down");
        assert_eq!(pull.pointer(true).sent(), Some(Action::List), "a peek");
        assert_eq!(pull.clicked(true).sent(), None, "already asked");
    }

    #[test]
    fn the_session_worked_in_last_is_first_and_the_rest_keep_the_agents_order() {
        let id = |s: &str| SessionId::new(s);
        let mut touched = Touched::default();
        let listing = [id("new"), id("a"), id("b"), id("c")];
        assert_eq!(ordered(&listing, &touched), listing, "nothing touched");
        touched.touch(&id("c"), 10);
        touched.touch(&id("new"), 20);
        assert_eq!(
            ordered(&listing, &touched),
            [id("new"), id("c"), id("a"), id("b")]
        );
        touched.touch(&id("b"), 30);
        touched.touch(&id("new"), 5);
        assert_eq!(touched.at(&id("new")), Some(20), "never older");
        assert_eq!(
            ordered(&[id("b"), id("a"), id("b")], &touched),
            [id("b"), id("a")],
            "each once"
        );
    }

    #[test]
    fn the_pointer_at_the_notch_peeks_and_leaving_withdraws() {
        let mut pull = Pull::default();
        assert_eq!(pull.pointer(true), Step::Peek);
        assert_eq!(pull.pointer(true), Step::Nothing, "still there");
        assert_eq!(pull.pointer(false), Step::Withdraw);
        assert_eq!(pull, Pull::Away);
    }

    #[test]
    fn a_click_at_the_peek_opens_it_and_the_pointer_leaving_then_changes_nothing() {
        let mut pull = Pull::default();
        pull.pointer(true);
        assert_eq!(pull.clicked(true), Step::Settle);
        assert!(pull.is_open());
        assert_eq!(pull.pointer(false), Step::Nothing, "open stays open");
        assert_eq!(pull.pointer(true), Step::Nothing);
    }

    #[test]
    fn a_click_away_from_the_notch_opens_nothing() {
        let mut pull = Pull::default();
        assert_eq!(pull.clicked(true), Step::Nothing, "nothing peeking");
        pull.pointer(true);
        assert_eq!(pull.clicked(false), Step::Nothing);
        assert_eq!(pull, Pull::Peeking);
    }

    #[test]
    fn a_click_elsewhere_puts_an_open_panel_down() {
        for near in [false, true] {
            let mut pull = Pull::Open;
            assert_eq!(pull.clicked(near), Step::Hide, "near the notch: {near}");
            assert_eq!(pull, Pull::Away);
        }
    }

    #[test]
    fn the_menu_bar_item_opens_from_a_peek_and_puts_an_open_panel_down() {
        let mut pull = Pull::default();
        pull.pointer(true);
        assert_eq!(pull.toggled(), Step::Settle);
        assert_eq!(pull.toggled(), Step::Hide);
        assert_eq!(pull, Pull::Away);
    }

    /// Brought out for a conversation, the panel opens from away or a peek,
    /// and an open one stays open — never put down, as a toggle would.
    #[test]
    fn opening_for_a_conversation_opens_from_anywhere_and_never_closes() {
        let mut pull = Pull::Away;
        assert_eq!(pull.opened(), Step::Show);
        assert_eq!(pull, Pull::Open);
        assert_eq!(pull.opened(), Step::Nothing);
        assert_eq!(pull, Pull::Open);
        let mut pull = Pull::Peeking;
        assert_eq!(pull.opened(), Step::Settle);
        assert_eq!(pull, Pull::Open);
    }

    #[test]
    fn closing_puts_it_away_from_wherever_it_is() {
        let mut pull = Pull::Open;
        assert_eq!(pull.closed(), Step::Hide);
        let mut pull = Pull::Peeking;
        assert_eq!(pull.closed(), Step::Withdraw);
        assert_eq!(pull.closed(), Step::Nothing);
    }

    #[test]
    fn a_peek_is_its_handle_and_a_conversation_widens_the_window() {
        assert_eq!(extent(Pull::Peeking, false), Extent::Handle);
        assert_eq!(
            extent(Pull::Peeking, true),
            Extent::Handle,
            "whatever it holds"
        );
        assert_eq!(extent(Pull::Open, false), Extent::List);
        assert_eq!(extent(Pull::Open, true), Extent::Conversation);
    }

    fn opened(id: &str, replay: &[SessionUpdate]) -> Open {
        Open {
            id: SessionId::new(id),
            info: SessionInfoUpdate::default(),
            replay: replay.to_vec().into(),
        }
    }

    fn panel(open: Vec<Open>, current: Option<&str>) -> Panel {
        Panel {
            listing: Listing::Unasked,
            open,
            current: current.map(SessionId::new),
            loading: Vec::new(),
            asking: false,
            refused: None,
        }
    }

    /// Where a conversation's session stands is read from that session
    /// alone: a refusal, or a request out, about any other changes nothing,
    /// and one neither open nor loading never says it is opening.
    #[test]
    fn carried_a_conversation_says_whether_its_session_is_open_loading_or_neither() {
        let s = SessionId::new("a");
        let mut shown = panel(Vec::new(), None);
        shown.asking = true;
        assert_eq!(
            standing(&shown, &s),
            Standing::Closed,
            "another request out"
        );
        shown.loading = vec![s.clone()];
        shown.refused = Some("about another".to_owned());
        assert_eq!(standing(&shown, &s), Standing::Loading);
        shown.loading.clear();
        shown.open = vec![opened("a", &[])];
        assert_eq!(standing(&shown, &s), Standing::Open);
        assert_ne!(
            placeholder(Standing::Closed),
            placeholder(Standing::Loading)
        );
    }

    fn listed(id: &str, title: Option<&str>, cwd: &str, updated: Option<&str>) -> SessionInfo {
        SessionInfo::new(SessionId::new(id), std::path::PathBuf::from(cwd))
            .title(title.map(str::to_owned))
            .updated_at(updated.map(str::to_owned))
    }

    /// A row is named by what the person last asked in it, then the
    /// agent's title, then where it works, and never by its identifier;
    /// where it works is said once.
    #[test]
    fn carried_a_row_is_named_by_the_persons_words_then_the_agents_then_where_it_works() {
        let mut shown = panel(vec![opened("fresh", &[])], Some("fresh"));
        shown.listing = Listing::Listed(
            vec![
                listed(
                    "asked",
                    Some("Agent's"),
                    "/work",
                    Some("2026-09-22T10:00:00Z"),
                ),
                listed("titled", Some("Agent's"), "/work", None),
                listed("bare", None, "/work", None),
            ],
            false,
        );
        let recent = |id: &SessionId| Recent {
            asked: (id.0.as_ref() == "asked").then(|| "what is this".to_owned()),
            ..Recent::default()
        };
        let all = rows(&shown, &recent, &Touched::default());
        let named: Vec<(&str, Option<&str>)> = all
            .iter()
            .map(|row| (row.title.as_str(), row.cwd.as_deref()))
            .collect();
        assert_eq!(
            named,
            [
                (UNNAMED, None),
                ("what is this", Some("/work")),
                ("Agent's", Some("/work")),
                ("/work", None),
            ],
            "open and unlisted first; then the listing"
        );
        assert!(all[0].open && all[0].current);
        assert_eq!(
            all[1].at,
            Some(At::Agent("2026-09-22T10:00:00Z".to_owned()))
        );
        assert_eq!(all[2].at, None);
    }

    /// A row worked in this run reads when; one whose reply is still coming,
    /// with no time known, reads `NOW` and says it is in progress.
    #[test]
    fn a_row_worked_in_reads_when_and_a_reply_still_coming_says_so() {
        let shown = panel(vec![opened("a", &[]), opened("b", &[])], None);
        let recent = |id: &SessionId| Recent {
            running: id.0.as_ref() == "b",
            ..Recent::default()
        };
        let mut touched = Touched::default();
        touched.touch(&SessionId::new("a"), 1_000);
        let all = rows(&shown, &recent, &touched);
        assert_eq!(all[0].at, Some(At::Instant(1_000)));
        assert_eq!(all[1].at, Some(At::Words(NOW)));
        assert_eq!(all[1].running, Some(IN_PROGRESS));
        assert_eq!(all[0].running, None);
    }

    #[test]
    fn a_new_panel_tells_a_started_session_from_a_loaded_one() {
        use agent_client_protocol_schema::v1::{ContentBlock, ContentChunk};
        let said = [SessionUpdate::AgentMessageChunk(ContentChunk::new(
            ContentBlock::from("x"),
        ))];
        let s = |id: &str| SessionId::new(id);
        let mut replays = Replays::default();

        let new = opened("new", &[]);
        let loaded = opened("loaded", &said);
        let empty = opened("empty", &[]);
        let first = replays.reloaded(
            &[new.clone(), loaded.clone(), empty.clone()],
            Some(&s("empty")),
        );
        assert_eq!(first.started, [s("new")], "a picked load is not a start");
        assert_eq!(first.replayed, [s("loaded")]);

        let again = replays.reloaded(&[new.clone(), loaded.clone(), empty.clone()], None);
        assert_eq!(again, Reloaded::default(), "the same panel changes nothing");

        let reloaded = opened("loaded", &said);
        let after = replays.reloaded(&[new, reloaded, empty], None);
        assert_eq!(after.replayed, [s("loaded")], "loaded again");
        assert!(after.started.is_empty());
    }
}
