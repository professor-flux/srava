//! What Session Manager holds: the open sessions and what the agent has
//! said of each, the current one, the listing, and what the agent supports.
//! Pure.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol_schema::MaybeUndefined;
use agent_client_protocol_schema::v1::SessionInfo;
use srava_agent_link::InitializeResponse;

use crate::contract::{Action, Open, Panel, SessionId, SessionInfoUpdate, SessionUpdate, Unopened};

/// What the agent said it supports, read once from `Ready`.
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per capability ACP advertises, each read on its own"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Supports {
    list: bool,
    load: bool,
    resume: bool,
    close: bool,
}

impl Supports {
    pub(crate) fn of(ready: &InitializeResponse) -> Self {
        let capabilities = &ready.agent_capabilities;
        let sessions = &capabilities.session_capabilities;
        Self {
            list: sessions.list.is_some(),
            load: capabilities.load_session,
            resume: sessions.resume.is_some(),
            close: sessions.close.is_some(),
        }
    }

    /// Whether ACP lets `action` be sent to this agent: the one table.
    ///
    /// `session/new` is every agent's, and choosing sends nothing. `More`
    /// continues a listing, so it needs what `List` needs.
    pub(crate) const fn allows(self, action: &Action) -> bool {
        match action {
            Action::List | Action::More => self.list,
            Action::Load(_) => self.load,
            Action::Resume(_) => self.resume,
            Action::Close(_) => self.close,
            Action::New | Action::Choose(_) => true,
        }
    }
}

/// Where the agent is: what it supports is known only once it is ready, and
/// nothing is sent once it has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Agent {
    Starting,
    Ready(Supports),
    Left,
}

/// An `ensure` waiting for a session, and why the last `session/new` sent
/// while it waited failed, if one did.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) enum Ensure {
    #[default]
    Idle,
    Waiting {
        why: Option<Unopened>,
    },
}

/// Which wait for a session: the count of waits begun when it began.
pub(crate) type Wait = u64;

/// What the agent's last `session/list`, and any further page fetched since,
/// answered.
#[derive(Clone, Default)]
pub(crate) enum Listed {
    #[default]
    Unasked,
    /// Every session held so far — the first page and any `More` has
    /// fetched — and the agent's cursor to fetch beyond it, if it gave one.
    Answered {
        sessions: Vec<SessionInfo>,
        cursor: Option<String>,
    },
    Failed(String),
}

/// How many, never a title: a title is the agent's text, and may name a
/// person's work.
impl fmt::Debug for Listed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unasked => f.write_str("Unasked"),
            Self::Answered { sessions, cursor } => f
                .debug_struct("Answered")
                .field("sessions", &sessions.len())
                .field("more", &cursor.is_some())
                .finish(),
            Self::Failed(_) => f.debug_struct("Failed").finish_non_exhaustive(),
        }
    }
}

pub(crate) struct State {
    /// Where a new session works.
    pub(crate) cwd: PathBuf,
    /// Where the agent is in its one life.
    pub(crate) agent: Agent,
    /// Whether an `ensure` waits for a session, and why the last
    /// `session/new` sent while it waited failed.
    pub(crate) ensure: Ensure,
    /// Waits for a session begun so far; the current one's number.
    pub(crate) waits: Wait,
    open: Vec<Open>,
    current: Option<SessionId>,
    /// Sessions being loaded, and what the agent has replayed of each so far.
    pub(crate) loading: Vec<(SessionId, Replayed)>,
    pub(crate) listed: Listed,
    /// How many `panel::MOST`-sized pages of `listed`'s sessions the panel
    /// currently shows: one to start, one more with each `More`, reset to
    /// one by a fresh `List`.
    pub(crate) pages: usize,
    /// Which listing `More` continues, bumped by every fresh `List`: a
    /// `More` answered after a later `List` was sent names a listing that is
    /// no longer current, and its page is not this one's to append.
    pub(crate) listing_id: u64,
    /// Requests sent and not yet answered.
    pub(crate) out: usize,
    /// Of those, the `session/new`s.
    pub(crate) opening: usize,
    pub(crate) refused: Option<String>,
    /// The panel as last shown, so it is sent again only when it changes.
    pub(crate) shown: Option<Panel>,
}

/// The shape, never a title, what was said, or a refusal's words.
impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("State")
            .field("agent", &self.agent)
            .field("ensure", &matches!(self.ensure, Ensure::Waiting { .. }))
            .field("waits", &self.waits)
            .field("open", &self.open)
            .field("current", &self.current)
            .field(
                "loading",
                &self
                    .loading
                    .iter()
                    .map(|(id, replayed)| {
                        (
                            id,
                            matches!(replayed.info.title, MaybeUndefined::Value(_)),
                            replayed.replay.len(),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
            .field("listed", &self.listed)
            .field("out", &self.out)
            .field("opening", &self.opening)
            .field("refused", &self.refused.is_some())
            .field("shown", &self.shown.is_some())
            .finish_non_exhaustive()
    }
}

impl State {
    pub(crate) const fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            agent: Agent::Starting,
            ensure: Ensure::Idle,
            waits: 0,
            open: Vec::new(),
            current: None,
            loading: Vec::new(),
            listed: Listed::Unasked,
            pages: 1,
            listing_id: 0,
            out: 0,
            opening: 0,
            refused: None,
            shown: None,
        }
    }

    pub(crate) fn open(&self) -> &[Open] {
        &self.open
    }

    pub(crate) const fn current(&self) -> Option<&SessionId> {
        self.current.as_ref()
    }

    pub(crate) fn is_open(&self, id: &SessionId) -> bool {
        self.open.iter().any(|open| open.id == *id)
    }

    /// Where `id` already works: the `cwd` the agent listed for it, or the
    /// directory Session Manager was built with when this run never listed
    /// it. `Load` and `Resume` name a session that already has a `cwd`;
    /// sending srava's own would ask the agent to move it.
    pub(crate) fn cwd_of(&self, id: &SessionId) -> PathBuf {
        if let Listed::Answered { sessions, .. } = &self.listed
            && let Some(info) = sessions.iter().find(|info| info.session_id == *id)
        {
            return info.cwd.clone();
        }
        self.cwd.clone()
    }

    /// The one place the current session is set, and only to one that is
    /// open: Addressing then has one site to guard.
    pub(crate) fn set_current(&mut self, to: Option<SessionId>) {
        if to.as_ref().is_some_and(|id| !self.is_open(id)) {
            return;
        }
        self.current = to;
    }

    /// A session the agent now holds open, with what has been said of it so
    /// far — replacing what was held, since loading one already open
    /// replays it whole.
    pub(crate) fn opened(&mut self, id: SessionId, replayed: Replayed) {
        let Replayed { info, replay } = replayed;
        let replay: Arc<[SessionUpdate]> = replay.into();
        if let Some(open) = self.open.iter_mut().find(|open| open.id == id) {
            open.info = info;
            open.replay = replay;
        } else {
            self.open.push(Open { id, info, replay });
        }
    }

    /// A session the agent no longer holds open.
    pub(crate) fn closed(&mut self, id: &SessionId) {
        self.open.retain(|open| open.id != *id);
        if self.current.as_ref() == Some(id) {
            self.set_current(None);
        }
    }

    /// Nothing is open: the agent left.
    pub(crate) fn forget_all(&mut self) {
        self.open.clear();
        self.loading.clear();
        self.set_current(None);
    }

    /// Where an update for `id` belongs: a replay under way, before the
    /// session's info, since loading one already open replaces it.
    pub(crate) fn info_of(&mut self, id: &SessionId) -> Option<&mut SessionInfoUpdate> {
        if let Some(index) = self.loading.iter().position(|(loading, _)| loading == id) {
            return Some(&mut self.loading[index].1.info);
        }
        self.open
            .iter_mut()
            .find(|open| open.id == *id)
            .map(|open| &mut open.info)
    }
}

/// What the agent has replayed of a session being loaded: its info, and
/// every update, in order.
#[derive(Default)]
pub(crate) struct Replayed {
    pub(crate) info: SessionInfoUpdate,
    pub(crate) replay: Vec<SessionUpdate>,
}

impl State {
    /// Keeps an update the agent sent for a session being loaded, as part of
    /// its replay. `false` when the session is not loading.
    pub(crate) fn replayed(&mut self, id: &SessionId, update: &SessionUpdate) -> bool {
        let Some((_, replayed)) = self.loading.iter_mut().find(|(loading, _)| loading == id) else {
            return false;
        };
        replayed.replay.push(update.clone());
        true
    }
}

/// What an update says of a session, laid over what was known: a field it
/// leaves out keeps its value, and one set to null is cleared (ACP).
pub(crate) fn told(info: &mut SessionInfoUpdate, update: SessionInfoUpdate) {
    if !update.title.is_undefined() {
        info.title = update.title;
    }
    if !update.updated_at.is_undefined() {
        info.updated_at = update.updated_at;
    }
    if update.meta.is_some() {
        info.meta = update.meta;
    }
}
