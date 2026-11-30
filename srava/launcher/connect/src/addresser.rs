//! The part that holds addressing under its own lock
//! (`launcher/docs/design.md` §3, Threads). It steps on whichever thread
//! reports to it — Prompt Builder's or Agent Link's — and hands on what each
//! step decided with no lock held, in the order the steps were taken.

use core::fmt;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use srava_prompt_builder::Prompts;
use srava_session_manager::ChosenSession;
use srava_turn_view::Turns;

use crate::addressing::{self, Addressing, Asked, Hand, Input};

/// Prompt Builder's prompts and Session Manager's reports, connected to
/// Turn View.
pub struct Addresser {
    inner: Mutex<Inner>,
    chosen: Arc<dyn ChosenSession>,
    turns: Arc<dyn Turns>,
}

#[derive(Default)]
struct Inner {
    addressing: Addressing,
    /// What the steps taken so far decided and nobody has handed on.
    queue: VecDeque<Hand>,
    /// A caller is handing on the queue: one arriving meanwhile queues and
    /// returns, so what one step decided goes before what the next did.
    draining: bool,
}

/// The type only: what waits is a person's prompt.
impl fmt::Debug for Addresser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Addresser").finish_non_exhaustive()
    }
}

impl Addresser {
    /// Connects Prompt Builder's prompts and Session Manager's reports to
    /// Turn View. Each listener holds the Addresser weakly; whoever holds
    /// the returned value keeps the connection, and Session Manager and Turn
    /// View with it.
    pub fn connect(
        prompts: &dyn Prompts,
        chosen: Arc<dyn ChosenSession>,
        turns: Arc<dyn Turns>,
    ) -> Arc<Self> {
        let this = Arc::new(Self {
            inner: Mutex::new(Inner::default()),
            chosen,
            turns,
        });
        // `watch` reports at once, so the current session is known before
        // the first prompt can arrive.
        let weak = Arc::downgrade(&this);
        this.chosen.watch(Arc::new(move |session| {
            if let Some(this) = weak.upgrade() {
                this.take(Input::Reported(session));
            }
        }));
        let weak = Arc::downgrade(&this);
        this.chosen.unopened(Arc::new(move |why| {
            if let Some(this) = weak.upgrade() {
                this.take(Input::Unopened(why));
            }
        }));
        let weak = Arc::downgrade(&this);
        prompts.start(Arc::new(move |prompt| {
            if let Some(this) = weak.upgrade() {
                this.take(Input::Prompt(prompt.to, Asked(prompt.blocks)));
            }
        }));
        this
    }

    /// One input stepped under the lock, then what it decided handed on
    /// with no lock held — unless another caller is already handing on,
    /// which then hands this on too, after what came before it.
    fn take(&self, input: Input) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(hand) = addressing::step(&mut inner.addressing, input) {
                inner.queue.push_back(hand);
            }
            if inner.draining {
                return;
            }
            inner.draining = true;
        }
        loop {
            let next = {
                let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                let next = inner.queue.pop_front();
                if next.is_none() {
                    inner.draining = false;
                }
                next
            };
            match next {
                Some(Hand::Prompt(session, asked)) => self.turns.prompt(session, asked.0),
                Some(Hand::Ensure) => self.chosen.ensure(),
                Some(Hand::Unsent(asked, why)) => self.turns.unsent(asked.0, why),
                None => return,
            }
        }
    }
}
