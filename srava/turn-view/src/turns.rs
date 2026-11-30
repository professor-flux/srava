//! The one part that touches the world: holds the state under one lock,
//! sends through Agent Link, and calls each screen's `show`. It decides
//! nothing; every rule is in `step` or `showing`.
//!
//! What a step causes is queued under the lock and delivered, in the order
//! the steps were taken, by one caller at a time with no lock held. A
//! listener may then call `prompt` from inside `show`, and a reply Agent
//! Link gives inside `request` is still shown after the list that shows its
//! prompt was sent.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use srava_agent_link::{AgentLink, ClientNotification, ClientRequest, Event};

use crate::contract::{
    ContentBlock, Question, QuestionScreen, SessionId, Turn, TurnScreen, Turns, Unopened,
};
use crate::showing;
use crate::state::State;
use crate::step::{Input, Send, step};

/// Turn View, over one Agent Link and its two screens.
pub struct TurnView {
    link: Arc<dyn AgentLink>,
    turns: Arc<dyn TurnScreen>,
    questions: Arc<dyn QuestionScreen>,
    /// Itself, for the callbacks it hands out: one holding it strongly would
    /// keep it alive from inside the link and the screen it owns.
    this: Weak<Self>,
    inner: Mutex<Inner>,
}

struct Inner {
    state: State,
    /// What the steps taken so far have caused and nobody has delivered.
    queue: VecDeque<Effect>,
    /// Whether a caller is delivering the queue now.
    draining: bool,
    /// The questions last queued to be shown, so a step that leaves them
    /// as they were does not show them again.
    questions: Option<Vec<Question>>,
    /// The faces of the turns last queued to be shown, so a step that
    /// leaves them as they were does not show them again.
    turns: Option<Vec<showing::Face>>,
}

enum Effect {
    Send(Box<Send>),
    ShowTurns(Vec<Turn>),
    ShowQuestions(Vec<Question>),
}

impl fmt::Debug for TurnView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TurnView").finish_non_exhaustive()
    }
}

impl TurnView {
    /// Starts the question screen.
    pub fn new(
        link: Arc<dyn AgentLink>,
        turns: Arc<dyn TurnScreen>,
        questions: Arc<dyn QuestionScreen>,
    ) -> Arc<Self> {
        let view = Arc::new_cyclic(|this| Self {
            link,
            turns,
            questions,
            this: this.clone(),
            inner: Mutex::new(Inner {
                state: State::default(),
                queue: VecDeque::new(),
                draining: false,
                questions: None,
                turns: None,
            }),
        });
        let this = Arc::downgrade(&view);
        view.questions.start(Arc::new(move |action| {
            if let Some(this) = this.upgrade() {
                this.take(Input::Action(action));
            }
        }));
        view
    }

    /// Everything Agent Link reports.
    pub fn heard(&self, event: Event) {
        self.take(Input::Event(event));
    }

    /// One input stepped, and what it caused queued, then delivered.
    fn take(&self, input: Input) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let Inner {
                state,
                queue,
                questions,
                turns,
                ..
            } = &mut *inner;
            queue.extend(
                step(state, input)
                    .into_iter()
                    .map(|send| Effect::Send(Box::new(send))),
            );
            let faces = showing::faces(state);
            if turns.as_ref() != Some(&faces) {
                *turns = Some(faces);
                queue.push_back(Effect::ShowTurns(showing::turns(state)));
            }
            let now = showing::questions(state);
            if questions.as_ref() != Some(&now) {
                *questions = Some(now.clone());
                queue.push_back(Effect::ShowQuestions(now));
            }
        }
        self.drain();
    }

    /// Delivers the queue unless another caller already is: that one will
    /// deliver what was just queued, in order.
    fn drain(&self) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.draining {
                return;
            }
            inner.draining = true;
        }
        loop {
            let effect = {
                let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(effect) = inner.queue.pop_front() else {
                    inner.draining = false;
                    return;
                };
                effect
            };
            match effect {
                Effect::Send(send) => self.send(*send),
                Effect::ShowTurns(turns) => self.turns.show(turns),
                Effect::ShowQuestions(questions) => self.questions.show(questions),
            }
        }
    }

    fn send(&self, send: Send) {
        match send {
            Send::Prompt(turn, request) => {
                let this = self.this.clone();
                self.link.request(
                    ClientRequest::PromptRequest(request),
                    Box::new(move |reply| {
                        if let Some(this) = this.upgrade() {
                            this.take(Input::Reply(turn, reply));
                        }
                    }),
                );
            }
            Send::Cancel(cancel) => self
                .link
                .notify(ClientNotification::CancelNotification(cancel)),
            Send::Answer(id, response) => self.link.answer(id, response),
        }
    }
}

impl Turns for TurnView {
    fn prompt(&self, session: SessionId, asked: Vec<ContentBlock>) {
        self.take(Input::Prompt(session, Arc::from(asked)));
    }

    fn unsent(&self, asked: Vec<ContentBlock>, why: Unopened) {
        self.take(Input::Unsent(Arc::from(asked), why));
    }
}
