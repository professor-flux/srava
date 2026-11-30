//! Session Manager's screen, against a real window.
//!
//! A renderer and nothing more. What the panel shows is Session Manager's
//! `Panel`, decided there where a test can reach it with no screen; what
//! lives here is the window it is drawn in, and what a person did, handed
//! back as Session Manager's `Action`.
//!
//! Picking a session opens its conversation beside the list, drawn from
//! what Session Manager holds of it and every turn Turn View has shown for
//! it (`screens::sessions::conversation`); a person writes to it there, as
//! Prompt Builder's `ChatScreen`.
//!
//! **The panel is opened by a person and closed by one.** It is not a card
//! an event raises: no gesture and no agent message puts it up, so it has no
//! stack and no arming. It is pulled down from under the notch — peeking
//! while the pointer is there, opened by a click — or opened from the menu
//! bar, and hidden when done with — closed, or a click outside it
//! (`screens::sessions::Pull`).

pub(crate) mod contract;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use srava_prompt_builder::{Chat, ChatScreen, Text};
use srava_session_manager::Emit;
use srava_session_manager::{Action, Panel, SessionId, SessionsScreen};
use srava_turn_view::{Turn, TurnScreen};

use self::contract::{Conversation, SessionsPanel, SessionsTold};
use crate::bridge::page::Page;
use crate::screens::keyboard::{Cards, Keyboard, keyboard};
use crate::screens::sessions::conversation::{Exchange, Kept, exchanges, recent};
use crate::screens::sessions::{Extent, Pull, Replays, Step, Touched, extent};
use crate::window::place::{PEEK, at_notch};
use crate::window::presence::{Move, Presence};
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// The renderer, watching the notch for a person opening it.
pub(crate) fn wire(
    window: Arc<Surface>,
    cards: Arc<Cards>,
    answer: Arc<Surface>,
    question: Arc<Surface>,
) -> Arc<SessionsPresent> {
    let present = Arc::new(SessionsPresent::new(
        Arc::clone(&window),
        cards,
        answer,
        question,
    ));
    watch_the_notch(window, &present);
    present
}

/// How often the pointer is read against the notch. The pointer over the
/// menu bar is over no window of anybody's, so no event says it arrived
/// there; it is read instead, often enough that the peek follows the hand.
const NOTCH_POLL: Duration = Duration::from_millis(50);

/// Peeks the panel while the pointer is at the notch, and opens it on a
/// click there, for the life of the process.
fn watch_the_notch(window: Arc<Surface>, present: &Arc<SessionsPresent>) {
    {
        let present = Arc::clone(present);
        window.on_clicks_elsewhere(move || present.clicked_elsewhere());
    }
    let present = Arc::clone(present);
    let watching = std::thread::Builder::new()
        .name("srava-notch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(NOTCH_POLL);
                let present = Arc::clone(&present);
                window.read_notch(PANEL_WIDTH, move |pointer, zone| {
                    present.pointed(pointer, zone);
                });
            }
        });
    if let Err(e) = watching {
        tracing::warn!(
            error = %e,
            "the notch is not watched; the menu bar item still opens the panel"
        );
    }
}

/// What the sessions window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Sessions.label(),
    page: "sessions.html",
    title: "srava — sessions",
};

/// The panel's own width: the rail's 56 and the list's 260 side by side.
/// Srava's own choice of size, not a design value. A column under the notch, not
/// a sheet across the screen; the notch is widened to it
/// (`place::notch`). The page rests the closed panel at it:
/// `--sessions-panel-width`.
pub(crate) const PANEL_WIDTH: f64 = 56.0 + 260.0;

/// Beside the panel, its close button (`size-8`) and the gap before it
/// (`gap-2`). The window carries it on both sides, so the
/// panel hangs centred under the notch while the button stands outside it.
const CLOSE_ASIDE: f64 = 32.0 + 8.0;

/// The closed panel's reach: the panel, and its close button's room on
/// either side, so the panel hangs centred under the notch. The window takes
/// the pointer over this strip alone while no conversation is open
/// (`place::within`). Generated into the page as `--sessions-width`.
pub(crate) const SESSIONS_WIDTH: f64 = PANEL_WIDTH + 2.0 * CLOSE_ASIDE;

/// The panel's height, whatever its list holds. A list longer than it scrolls; an agent with
/// many sessions is not a reason for a window to cover the screen a person
/// is choosing against. `--sessions-max-h`.
pub(crate) const SESSIONS_MAX_HEIGHT: f64 = 600.0;

/// The conversation pane's width, beside the list: wide enough for a
/// reply's paragraphs and a two-column table. `--conversation-width`.
pub(crate) const CONVERSATION_WIDTH: f64 = 480.0;

/// With a conversation open, the panel holds the pane too: the rail and
/// list, a gap before the pane (`ml-1`, 4), the pane, and the panel's own
/// ground showing past it (`mr-2`, 8). The close button outside the panel
/// is not drawn then, as the design draws it.
///
/// The window is this wide whenever the panel is open, conversation or not:
/// resized, a webview shows its last drawing at the new frame's corner for
/// a frame or two before it draws again, and the panel would jump. So the
/// panel opens and closes onto a conversation inside the page, on a window
/// that never changes, clear and letting the pointer through wherever the
/// panel does not reach. `--sessions-open-width`.
pub(crate) const OPEN_WIDTH: f64 = PANEL_WIDTH + 4.0 + CONVERSATION_WIDTH + 8.0;

/// With a conversation open the window is the panel's height still.
/// `--conversation-max-h`.
pub(crate) const CONVERSATION_MAX_HEIGHT: f64 = SESSIONS_MAX_HEIGHT;

/// How wide the panel reaches at `extent`, centred in its window: what takes
/// the pointer, beside which it goes through to whatever is beneath.
fn reach(extent: Extent) -> f64 {
    match extent {
        Extent::Conversation => OPEN_WIDTH,
        Extent::List | Extent::Handle => SESSIONS_WIDTH,
    }
}

/// Draws the sessions panel, and hands back what a person did on it.
pub(crate) struct SessionsPresent {
    surface: Arc<Surface>,
    /// The panel's page, told only what the sessions panel can be told.
    page: Page<SessionsTold>,
    /// Where a person's actions go: Session Manager, once it has started
    /// this screen.
    emit: Mutex<Option<Emit<Action>>>,
    /// What this panel and the two cards share: whether the panel is up, so
    /// it keeps the keyboard over the other cards while it is.
    cards: Arc<Cards>,
    /// The answer card's window, given the keyboard back when the panel goes
    /// down and no question stands.
    answer: Arc<Surface>,
    /// The consent card's window, given the keyboard back when the panel
    /// goes down over a standing question.
    question: Arc<Surface>,
    /// What the page was last told, so a change it would draw the same —
    /// the history of an open session growing — does not redraw it.
    last: Mutex<Option<SessionsPanel>>,
    presence: Mutex<Presence>,
    /// How far the panel is pulled down.
    pull: Mutex<Pull>,
    /// Whether the pointer was at the notch when last read, for a click
    /// that arrives between readings.
    near: AtomicBool,
    /// Whether the window stands at its peek: the next measurement of the
    /// list, once opened, brings it the rest of the way down.
    peeked: AtomicBool,
    /// Session Manager's panel as last shown, so a conversation can be
    /// drawn again when a turn changes. Held while a new one is read against
    /// the replays last seen and put in its place, so no redraw reads the
    /// old panel against what the new one made stale.
    panel: Mutex<Option<Panel>>,
    /// The session whose conversation is open beside the list.
    viewing: Mutex<Option<SessionId>>,
    /// Every turn Turn View has shown, per session.
    kept: Mutex<Kept>,
    /// Each open session's replay as last seen: a new one means it was
    /// loaded again, and replays the turns kept for it.
    replays: Mutex<Replays>,
    /// Each session's exchanges as last read, dropped when its replay or
    /// its turns change: a reply streaming in one session reads no other.
    exchanged: Mutex<Vec<(SessionId, Arc<[Exchange]>)>>,
    /// Where a message a person writes goes: Prompt Builder, once it has
    /// started this screen.
    chat: Mutex<Option<srava_prompt_builder::Emit<Chat>>>,
    /// When a person last worked in each session this run, which orders
    /// the list.
    touched: Mutex<Touched>,
}

/// The type and nothing else: a panel holds session titles, which are the
/// agent's text and may name a person's work.
impl fmt::Debug for SessionsPresent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionsPresent").finish_non_exhaustive()
    }
}

impl SessionsPresent {
    pub(crate) fn new(
        surface: Arc<Surface>,
        cards: Arc<Cards>,
        answer: Arc<Surface>,
        question: Arc<Surface>,
    ) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            emit: Mutex::new(None),
            cards,
            answer,
            question,
            last: Mutex::new(None),
            presence: Mutex::new(Presence::default()),
            pull: Mutex::new(Pull::default()),
            near: AtomicBool::new(false),
            peeked: AtomicBool::new(false),
            panel: Mutex::new(None),
            viewing: Mutex::new(None),
            kept: Mutex::new(Kept::default()),
            replays: Mutex::new(Replays::default()),
            exchanged: Mutex::new(Vec::new()),
            chat: Mutex::new(None),
            touched: Mutex::new(Touched::default()),
        }
    }

    /// What a person did, handed to Session Manager. Before it has started
    /// this screen there is nobody to hand it to, and it is logged.
    pub(crate) fn act(&self, action: Action) {
        let emit = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(emit) = emit {
            emit(action);
        } else {
            tracing::warn!("a sessions action arrived before anything could take it");
        }
    }

    /// Moves the window as `step` says, and sends Session Manager what it
    /// asks for. `pull` is released before anything moves.
    fn take(&self, step: Step) {
        match step {
            Step::Nothing => {}
            // Drawn again so a measurement follows, and the window appears
            // on it (`window::presence`) — peeking or open, as `pull` then
            // says.
            Step::Peek => self.drawn(),
            Step::Show => {
                self.cards.set_panel_up(true);
                self.drawn();
            }
            // The page draws the list in place of the handle, and its
            // measurement brings the window down (`measured`); not yet
            // appeared, it appears open.
            Step::Settle => {
                self.cards.set_panel_up(true);
                self.redraw();
            }
            Step::Withdraw => {
                let leave = self
                    .presence
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .left();
                // A peek never held the keyboard: nothing to hand back.
                if leave == Move::Leave {
                    self.surface.lift();
                }
            }
            Step::Hide => self.hide(),
        }
        // Put away, the conversation goes with it: the panel comes out
        // again as the list, the width of the notch's peek.
        if matches!(step, Step::Withdraw | Step::Hide) {
            self.peeked.store(false, Ordering::Relaxed);
            self.view(None);
        }
        if let Some(action) = step.sent() {
            self.act(action);
        }
    }

    fn drawn(&self) {
        self.presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drawn();
        // Turns that changed while it was away were not drawn then.
        self.redraw();
        self.page.resend();
    }

    fn pulled(&self, change: impl FnOnce(&mut Pull) -> Step) -> Step {
        change(&mut self.pull.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn pull(&self) -> Pull {
        *self.pull.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The menu bar's `Sessions…`: open, or down if open.
    pub(crate) fn toggle(&self) {
        self.take(self.pulled(Pull::toggled));
    }

    /// Take the panel down. A person is done with it; nothing is cancelled.
    pub(crate) fn close_panel(&self) {
        self.take(self.pulled(Pull::closed));
    }

    /// Where the pointer was read, against the notch of its screen.
    ///
    /// Open, the window is wider than the panel (`OPEN_WIDTH`), and the
    /// pointer is taken only over what the panel reaches now; beside it, it
    /// goes through to whatever is beneath, and a click there is a click
    /// elsewhere.
    pub(crate) fn pointed(&self, pointer: (f64, f64), zone: crate::window::place::Rect) {
        let near = at_notch(pointer, zone, self.pull() == Pull::Peeking);
        self.near.store(near, Ordering::Relaxed);
        self.take(self.pulled(|pull| pull.pointer(near)));
        if self.pull().is_open() {
            let reach = reach(extent(self.pull(), self.is_viewing()));
            self.surface.take_pointer_within(pointer, reach);
        }
    }

    /// A click in another application — the menu bar under the notch among
    /// them, and whatever is under a peek, which takes no click itself.
    pub(crate) fn clicked_elsewhere(&self) {
        let near = self.near.load(Ordering::Relaxed);
        self.take(self.pulled(|pull| pull.clicked(near)));
    }

    fn hide(&self) {
        self.cards.set_panel_up(false);
        let leave = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .left();
        if leave == Move::Leave {
            self.surface.hide();
            // The panel held the keyboard; it goes to whichever card
            // `screens::keyboard` names.
            match keyboard(self.cards.question_up(), self.cards.field_open()) {
                Keyboard::Question => self.question.return_keyboard(),
                Keyboard::Answer => self.answer.return_keyboard(),
                Keyboard::Panel => {}
            }
        }
    }

    /// The page reported the size of what it drew.
    ///
    /// A window appears on the measurement that follows a draw, never on the
    /// draw (`window::presence`): drawn into, it is still the last drawing's
    /// size.
    pub(crate) fn measured(&self, width: f64, height: f64) {
        let card = |own, ceiling| crate::window::size::card_size(width, height, own, ceiling);
        let size = match extent(self.pull(), self.is_viewing()) {
            Extent::Handle => Some((PEEK, PEEK)),
            Extent::List => card(OPEN_WIDTH, SESSIONS_MAX_HEIGHT),
            Extent::Conversation => card(OPEN_WIDTH, CONVERSATION_MAX_HEIGHT),
        };
        // What the page drew, and the room its shadow is drawn in.
        let Some(size) = size.map(crate::window::size::with_shadow) else {
            return;
        };
        self.surface
            .take_pointer_only_within(size, reach(extent(self.pull(), self.is_viewing())));
        let step = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .measured();
        match step {
            // Open, the panel holds the keyboard so Escape closes it, as
            // the consent card does; a peek holds nothing.
            Move::Appear if self.pull().is_open() => self.surface.drop_card(size, true),
            Move::Appear => {
                self.peeked.store(true, Ordering::Relaxed);
                self.surface.peek_card(size);
            }
            // The list, measured once opened from a peek: the rest of the
            // way down.
            Move::Resize if self.pull().is_open() && self.peeked.swap(false, Ordering::Relaxed) => {
                self.surface.settle_card(size);
            }
            Move::Resize => self.surface.resize_card(size),
            Move::Nothing | Move::Leave => {}
        }
    }

    /// Anything sent while the page was loading reached nothing, so it is
    /// sent again — to this window, and to no other.
    pub(crate) fn resend(&self) {
        self.page.resend();
    }
}

impl SessionsPresent {
    fn is_viewing(&self) -> bool {
        self.viewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Opens `session`'s conversation beside the list, or puts it away.
    pub(crate) fn view(&self, session: Option<SessionId>) {
        *self.viewing.lock().unwrap_or_else(PoisonError::into_inner) = session;
        self.redraw();
    }

    /// A message a person wrote in `session`'s conversation, handed to
    /// Prompt Builder with that session: where it goes is Launcher's to
    /// decide, not this panel's. Before Prompt Builder has started this
    /// screen there is nobody to hand it to, and it is logged — never the
    /// words.
    pub(crate) fn ask(&self, session: SessionId, text: String) {
        let chat = self
            .chat
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(chat) = chat {
            chat(Chat {
                session,
                text: Text::new(text),
            });
        } else {
            tracing::warn!("a message was written before anything could take it");
        }
    }

    /// Draws the panel again from what is held: Session Manager's panel,
    /// and the open conversation.
    fn redraw(&self) {
        let drawn = {
            let panel = self.panel.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(panel) = panel.as_ref() else {
                return;
            };
            let viewing = self
                .viewing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            let conversation = viewing
                .map(|id| Conversation::of(&id, panel, &self.exchanges_of(panel, &kept, &id)));
            let newest = |id: &SessionId| recent(&self.exchanges_of(panel, &kept, id));
            let touched = self.touched.lock().unwrap_or_else(PoisonError::into_inner);
            let peeking = self.pull() == Pull::Peeking;
            SessionsPanel::of(panel, conversation, &newest, &touched, peeking)
        };
        {
            let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            if last.as_ref() == Some(&drawn) {
                return;
            }
            *last = Some(drawn.clone());
        }
        self.page.send(SessionsTold::Panel(drawn));
    }

    /// `session`'s exchanges, read again only when its replay or its turns
    /// changed since last read (`stale`).
    fn exchanges_of(&self, panel: &Panel, kept: &Kept, session: &SessionId) -> Arc<[Exchange]> {
        let mut exchanged = self
            .exchanged
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, all)) = exchanged.iter().find(|(id, _)| id == session) {
            return Arc::clone(all);
        }
        let replay = panel
            .open
            .iter()
            .find(|open| open.id == *session)
            .map_or(&[][..], |open| &open.replay[..]);
        let all: Arc<[Exchange]> = exchanges(replay, kept.of(session)).into();
        exchanged.push((session.clone(), Arc::clone(&all)));
        all
    }

    /// What was read of `sessions`' exchanges no longer holds.
    fn stale(&self, sessions: &[SessionId]) {
        self.exchanged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(id, _)| !sessions.contains(id));
    }

    /// Reads a new panel against the replays last seen: a session loaded
    /// again forgets the turns kept for it, since its replay now holds them,
    /// and one started just now is worked in (`Replays::reloaded`).
    fn reloaded(&self, panel: &Panel) {
        let picked = self
            .viewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let reloaded = self
            .replays
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reloaded(&panel.open, picked.as_ref());
        {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            for session in &reloaded.replayed {
                kept.forget(session);
            }
        }
        self.stale(&reloaded.replayed);
        for session in &reloaded.started {
            self.touch(session);
        }
    }

    /// A person worked in `session` just now.
    fn touch(&self, session: &SessionId) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        self.touched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .touch(session, now);
    }
}

/// The panel's share of Turn View's turns: each is kept, and the panel
/// drawn again when one changed — a row's newest reply, or the open
/// conversation. The answer
/// card is Turn View's screen; this only reads what it is shown
/// (`TurnCards::also`).
impl TurnScreen for SessionsPresent {
    fn show(&self, turns: Vec<Turn>) {
        let keeping = self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep(&turns);
        self.stale(&keeping.changed);
        // A turn begun in a session is the person asking there.
        for session in &keeping.begun {
            self.touch(session);
        }
        // Each row says whether its reply is still coming, so any change is
        // drawn — while the panel is out. Away, it is drawn when it next
        // comes out (`drawn`).
        if !keeping.changed.is_empty() && self.pull() != Pull::Away {
            self.redraw();
        }
    }
}

/// Where a new reply is read (`screens::answer::turns::route`): the panel
/// says what it shows, and makes way when the answer card needs the
/// screen.
impl crate::screens::answer::turns::Conversing for SessionsPresent {
    fn reading(&self) -> crate::screens::answer::turns::Reading {
        use crate::screens::answer::turns::Reading;
        if !self.pull().is_open() {
            return Reading::Nothing;
        }
        self.viewing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .map_or(Reading::List, Reading::Conversation)
    }

    fn make_way(&self) {
        self.close_panel();
    }

    fn read(&self, session: SessionId) {
        *self.viewing.lock().unwrap_or_else(PoisonError::into_inner) = Some(session);
        match self.pulled(Pull::opened) {
            // Already open: only what it shows changed.
            Step::Nothing => self.redraw(),
            step => self.take(step),
        }
    }
}

impl ChatScreen for SessionsPresent {
    fn start(&self, emit: srava_prompt_builder::Emit<Chat>) {
        *self.chat.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }
}

impl SessionsScreen for SessionsPresent {
    fn start(&self, emit: Emit<Action>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }

    fn show(&self, panel: Panel) {
        {
            // Held from reading the new panel to putting it in place: a
            // redraw in between would read the old panel's replays into
            // exchanges the new one has just made stale, and keep them.
            let mut held = self.panel.lock().unwrap_or_else(PoisonError::into_inner);
            self.reloaded(&panel);
            *held = Some(panel);
        }
        self.redraw();
    }
}
