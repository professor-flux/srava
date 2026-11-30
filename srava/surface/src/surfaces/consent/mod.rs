//! `screens::consent`, against a real window.
//!
//! A renderer and nothing more. It holds no answer, decides no option, and
//! interprets no silence — `ConsentAsk` above it holds what is answerable,
//! `screens::consent::stack` which card is drawn and when it may be answered, and
//! the core decides what any of it means. What lives here is the message
//! the consent page draws, and the window.
//!
//! **The newest card is drawn, and withdrawal is by identity.** Several
//! questions can stand at once and there is one window, so drawing is
//! last-wins while taking one down must not blank the card on screen when it
//! was not the one showing.
//!
//! **Prompt Builder's grant cards stand in the same stack**
//! (`PermissionCards`). They answer no question the agent asked: "Open
//! Settings" reaches Prompt Builder, and nothing reaches the agent.

pub(crate) mod contract;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::screens::consent::grants::Grant;
use crate::screens::consent::stack::{Draw, Redraw, Stack, Standing, armed};
use crate::screens::consent::{grants, questions};
use agent_client_protocol_schema::rpc::RequestId;
use agent_client_protocol_schema::v1::{PermissionOptionId, RequestPermissionRequest};
use tracing::warn;

use self::contract::{Answers, ConsentCard, ConsentTold};
use crate::bridge::page::Page;
use crate::screens::keyboard::{Cards, Keyboard, keyboard, returned};
use crate::window::presence::{Move, Presence};
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// What the consent window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Consent.label(),
    page: "consent.html",
    title: "srava — consent",
};

/// The consent card's width.
///
/// Wide enough for a shell command to wrap only a few times, narrow enough to
/// read as a notification rather than a window.
/// Generated into the page as `--consent-width`.
pub(crate) const CONSENT_WIDTH: f64 = 420.0;

/// Draws the consent card.
pub(crate) struct ConsentPresent {
    surface: Arc<Surface>,
    /// The card's page, told only what the consent card can be told.
    page: Page<ConsentTold>,
    /// The card the keyboard goes back to when this one lifts.
    beneath: Arc<Surface>,
    /// The sessions panel's window: it keeps the keyboard over this one
    /// leaving, while it is up.
    panel: Arc<Surface>,
    /// What this card and the answer card share (`cards`): whether a question
    /// (this one) holds the keyboard, and whether the field on the card
    /// beneath is open.
    cards: Arc<Cards>,
    /// What a person calls each session, so a question names the one that
    /// asks it in words they saw.
    names: Arc<crate::screens::names::SessionNames>,
    standing: Mutex<Stack>,
    presence: Mutex<Presence>,
    /// The draw number of the card now on screen, or `None` when nothing
    /// stands: only a click naming this exact send can be armed
    /// (`screens::consent::stack::armed`).
    shown: Mutex<Option<Draw>>,
    /// The page's last report of a card drawn: which send, and when.
    reported: Mutex<Option<(Draw, Instant)>>,
    /// Where "Open Settings" goes: Prompt Builder, which opens its
    /// `Grants` there, once it has started its `PermissionScreen`
    /// (`PermissionCards`).
    on_open: Mutex<Option<srava_prompt_builder::Emit<srava_prompt_builder::Permission>>>,
}

/// The type and nothing else: a card holds agent-authored text.
impl fmt::Debug for ConsentPresent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConsentPresent").finish_non_exhaustive()
    }
}

impl ConsentPresent {
    pub(crate) fn new(
        surface: Arc<Surface>,
        beneath: Arc<Surface>,
        panel: Arc<Surface>,
        cards: Arc<Cards>,
        names: Arc<crate::screens::names::SessionNames>,
    ) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            beneath,
            panel,
            cards,
            names,
            standing: Mutex::new(Stack::default()),
            presence: Mutex::new(Presence::default()),
            shown: Mutex::new(None),
            reported: Mutex::new(None),
            on_open: Mutex::new(None),
        }
    }

    /// Sends the latest of each kind again, for a page that has just loaded.
    pub(crate) fn resend(&self) {
        self.page.resend();
    }

    /// The page reported drawing the card sent as `draw`: the moment that
    /// exact send could first have been seen.
    pub(crate) fn drawn(&self, draw: Draw) {
        *self.reported.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((draw, Instant::now()));
    }

    /// Whether a click or Escape naming `claimed` may be honoured
    /// (`screens::consent::stack::armed`): only the card now shown, and only
    /// once the page reported that exact send drawn at least `ARMING` ago. A
    /// click naming the card before it, or this one before its own report
    /// arrived, is refused rather than answered against another card's time.
    pub(crate) fn armed(&self, claimed: Draw) -> bool {
        let Some(shown) = *self.shown.lock().unwrap_or_else(PoisonError::into_inner) else {
            return false;
        };
        let reported = *self.reported.lock().unwrap_or_else(PoisonError::into_inner);
        armed(shown, claimed, reported, Instant::now())
    }

    /// A click or Escape came too soon to have been meant for the card it
    /// named. It answers nothing, and whatever is now on top is drawn again,
    /// as a fresh send with its own new draw number: the page disabled its
    /// buttons at the press, and the card must stay answerable for the press
    /// that means it — which now must wait for `ARMING` from this send, not
    /// the one the refused press named.
    pub(crate) fn too_soon(&self) {
        tracing::debug!("a card was answered before it could have been seen; drawn again");
        self.change(Stack::top);
    }

    /// The page measured the card it drew.
    pub(crate) fn measured(&self, width: f64, height: f64) {
        let Some(size) =
            crate::window::size::card_size(width, height, CONSENT_WIDTH, f64::INFINITY)
        else {
            return;
        };
        let step = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .measured();
        match step {
            // A question takes the keyboard, so Escape declines it — unless
            // the person's own field is open, which keeps it; the question
            // takes it when the field closes.
            Move::Appear => {
                let holder = keyboard(true, self.cards.field_open());
                self.surface.drop_card(size, holder == Keyboard::Question);
            }
            Move::Resize => self.surface.resize_card(size),
            Move::Nothing | Move::Leave => {}
        }
    }

    /// A person answered the card for `grant`.
    ///
    /// Nothing is reported to the agent: it asked no question. `open` is
    /// reported to Prompt Builder, which opens the pane that grants it; "Not
    /// now" only puts the card away, and the permission stays lacking until
    /// it is seen working. Either way the card comes down.
    ///
    /// Taken down by identity, as `withdraw` takes a question: the card
    /// names its grant and the page echoes it, so an answer arriving after
    /// another card was drawn over it still removes the card it was for, and
    /// the screen is redrawn only when that card was the one showing. A
    /// grant no longer standing has already been answered.
    pub(crate) fn granted(&self, grant: Grant, option: &str) {
        let mut open = false;
        self.change(|stack| {
            let Some(redraw) = stack.granted(grant) else {
                warn!(?grant, "a grant card was answered that is not standing");
                return Redraw::Nothing;
            };
            open = option == grants::OPEN_SETTINGS;
            redraw
        });
        if !open {
            return;
        }
        // Outside the stack's lock: Prompt Builder may show the cards again
        // from inside the call.
        let on_open = self
            .on_open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(on_open) = on_open {
            on_open(grants::permission_of(grant));
        } else {
            warn!(
                ?grant,
                "Open Settings was chosen before Prompt Builder started its screen"
            );
        }
    }

    /// The card for `grant` comes down with nothing opened: the permission
    /// is no longer lacking.
    pub(crate) fn cleared(&self, grant: Grant) {
        self.change(|stack| stack.granted(grant).unwrap_or(Redraw::Nothing));
    }

    /// Changes the stack and does to the screen what the change said, as
    /// one step under the stack's lock.
    ///
    /// The stack is changed from two threads — a grant answered on the main
    /// thread, where its command runs, and a question asked or withdrawn on the
    /// runtime's — so a redraw applied after the lock was released could
    /// reach the screen after a later change's, and draw a card that no
    /// longer stands. Holding the lock through the redraw is safe because
    /// nothing it reaches takes the lock again or waits on another thread:
    /// sending queues a script for the webview; lifting and handing back the
    /// keyboard are main-thread tasks that touch only a window and its
    /// motion, run at once when this is the main thread and queued when it
    /// is not; and `ConsentAsk` calls in here with its own lock released.
    fn change(&self, change: impl FnOnce(&mut Stack) -> Redraw) {
        let mut stack = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
        let redraw = change(&mut stack);
        self.apply(redraw);
    }

    /// Does to the screen what the stack said. Only under the stack's lock
    /// (`change`).
    fn apply(&self, redraw: Redraw) {
        match redraw {
            Redraw::Draw(card, draw) => self.draw(&card, draw),
            Redraw::Leave => self.leave(),
            Redraw::Nothing => {}
        }
    }

    fn draw(&self, standing: &Standing, draw: Draw) {
        let message = match standing {
            Standing::Question { id, card } => ConsentCard::of(
                card,
                Answers::Agent {
                    id: id.clone().into(),
                },
                draw,
            ),
            Standing::Grant(grant) => ConsentCard::of(
                &grants::grant_card(*grant),
                Answers::Srava {
                    grant: (*grant).into(),
                },
                draw,
            ),
        };
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = Some(draw);
        self.cards.set_question_up(true);
        self.presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drawn();
        self.page.send(ConsentTold::Card(message));
    }

    fn leave(&self) {
        let step = self
            .presence
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .left();
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.cards.set_question_up(false);
        if step == Move::Leave {
            self.surface.lift();
            // The question held the keyboard; it goes to the sessions panel
            // while that is up, and otherwise to whichever card
            // `screens::keyboard` names.
            match returned(self.cards.panel_up(), false, self.cards.field_open()) {
                Keyboard::Panel => self.panel.return_keyboard(),
                Keyboard::Answer | Keyboard::Question => self.beneath.return_keyboard(),
            }
        }
    }
}

impl questions::Present for ConsentPresent {
    fn ask(
        &self,
        id: &RequestId,
        session: &srava_turn_view::SessionId,
        request: &RequestPermissionRequest,
        options: &[PermissionOptionId],
    ) {
        let name = self.names.name(session);
        self.change(|stack| stack.ask(id.clone(), questions::card_of(&name, request, options)));
    }

    fn withdraw(&self, id: &RequestId) {
        self.change(|stack| stack.withdraw(id));
    }
}

impl grants::Grants for ConsentPresent {
    fn missing(&self, grant: Grant) {
        self.change(|stack| stack.missing(grant));
    }
}

/// Prompt Builder's `PermissionScreen`, as grant cards in the consent card's
/// stack. A permission raises its card each time it is shown lacking and
/// takes it down when it stops; "Not now" puts the card away on the screen
/// alone, and the permission stays lacking until it is seen working, its
/// card coming back the next time it is found lacking
/// (`prompt-builder/docs/design.md` §1).
pub(crate) struct PermissionCards {
    consent: Arc<ConsentPresent>,
    shown: Mutex<Vec<srava_prompt_builder::Permission>>,
}

impl fmt::Debug for PermissionCards {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PermissionCards").finish_non_exhaustive()
    }
}

impl PermissionCards {
    pub(crate) fn new(consent: Arc<ConsentPresent>) -> Self {
        Self {
            consent,
            shown: Mutex::new(Vec::new()),
        }
    }
}

impl srava_prompt_builder::PermissionScreen for PermissionCards {
    fn start(&self, emit: srava_prompt_builder::Emit<srava_prompt_builder::Grant>) {
        *self
            .consent
            .on_open
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(move |permission| {
            emit(srava_prompt_builder::Grant::OpenSettings(permission));
        }));
    }

    fn show(&self, lacking: Vec<srava_prompt_builder::Permission>) {
        let before = std::mem::replace(
            &mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner),
            lacking.clone(),
        );
        let (raised, cleared) = grants::raised_and_cleared(&before, &lacking);
        for permission in raised {
            grants::Grants::missing(&*self.consent, grants::grant_of(permission));
        }
        for permission in cleared {
            self.consent.cleared(grants::grant_of(permission));
        }
    }
}
