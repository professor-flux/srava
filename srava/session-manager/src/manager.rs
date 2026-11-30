//! The one part that touches the world: holds the state under one lock,
//! sends through Agent Link, and calls `watch`, `unopened` and `show`. It decides
//! nothing; every rule is in `step` or `panel`.
//!
//! What a step causes is queued under the lock and delivered, in the order
//! the steps were taken, by one caller at a time with no lock held. A
//! listener may then act on Session Manager from inside its callback, and
//! an answer Agent Link gives inside `request` is still delivered after
//! what the step that sent it caused.

use std::collections::VecDeque;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use srava_agent_link::{AgentLink, Event};

use crate::contract::{ChosenSession, Emit, Panel, SessionId, SessionsScreen, Unopened};
use crate::panel::fresh;
use crate::state::{State, Wait};
use crate::step::{Input, Request, settle, step, superseded};

/// Session Manager, over one Agent Link and one screen.
pub struct SessionManager {
    link: Arc<dyn AgentLink>,
    screen: Arc<dyn SessionsScreen>,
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
    listeners: Vec<Emit<Option<SessionId>>>,
    /// The current session as last reported, so `watch` hears only changes.
    reported: Option<SessionId>,
    /// Who is told why a waiting `ensure` ended with none opened.
    unopened: Vec<Emit<Unopened>>,
}

enum Effect {
    Send(Box<Request>),
    Show(Panel),
    Tell(Emit<Option<SessionId>>, Option<SessionId>),
    Unopened(Emit<Unopened>, Wait, Unopened),
}

impl fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionManager").finish_non_exhaustive()
    }
}

impl SessionManager {
    /// Built with the directory a new session works in. Starts the screen.
    pub fn new(
        link: Arc<dyn AgentLink>,
        screen: Arc<dyn SessionsScreen>,
        cwd: PathBuf,
    ) -> Arc<Self> {
        let manager = Arc::new_cyclic(|this| Self {
            link,
            screen,
            this: this.clone(),
            inner: Mutex::new(Inner {
                state: State::new(cwd),
                queue: VecDeque::new(),
                draining: false,
                listeners: Vec::new(),
                reported: None,
                unopened: Vec::new(),
            }),
        });
        let this = Arc::downgrade(&manager);
        manager.screen.start(Arc::new(move |action| {
            if let Some(this) = this.upgrade() {
                this.take(Input::Action(action));
            }
        }));
        manager
    }

    /// New sessions open in `cwd` from now on, and so does a `Load` or
    /// `Resume` of a session this run never listed. A session already open
    /// keeps the directory it opened in.
    pub fn directory(&self, cwd: PathBuf) {
        self.take(Input::Directory(cwd.into()));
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
                listeners,
                reported,
                unopened,
                ..
            } = &mut *inner;
            queue.extend(
                step(state, input)
                    .into_iter()
                    .map(|request| Effect::Send(Box::new(request))),
            );
            let current = state.current().cloned();
            if current != *reported {
                reported.clone_from(&current);
                queue.extend(
                    listeners
                        .iter()
                        .map(|listener| Effect::Tell(Arc::clone(listener), current.clone())),
                );
            }
            if let Some((wait, why)) = settle(state) {
                queue.extend(
                    unopened
                        .iter()
                        .map(|listener| Effect::Unopened(Arc::clone(listener), wait, why.clone())),
                );
            }
            if let Some(panel) = fresh(state) {
                queue.push_back(Effect::Show(panel));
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
            self.deliver(effect);
        }
    }

    fn deliver(&self, effect: Effect) {
        match effect {
            Effect::Send(send) => {
                let Request { request, sent } = *send;
                let this = self.this.clone();
                self.link.request(
                    request,
                    Box::new(move |reply| {
                        if let Some(this) = this.upgrade() {
                            this.take(Input::Reply(sent, reply));
                        }
                    }),
                );
            }
            Effect::Show(panel) => self.screen.show(panel),
            Effect::Tell(listener, current) => listener(current),
            Effect::Unopened(listener, wait, why) => {
                let stale = superseded(
                    &self
                        .inner
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .state,
                    wait,
                );
                if !stale {
                    listener(why);
                }
            }
        }
    }
}

impl ChosenSession for SessionManager {
    fn watch(&self, listener: Emit<Option<SessionId>>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let current = inner.reported.clone();
            inner.listeners.push(Arc::clone(&listener));
            inner.queue.push_back(Effect::Tell(listener, current));
        }
        self.drain();
    }

    fn ensure(&self) {
        self.take(Input::Ensure);
    }

    fn unopened(&self, listener: Emit<Unopened>) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unopened
            .push(listener);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, PoisonError, Weak};

    use agent_client_protocol_schema::ProtocolVersion;
    use agent_client_protocol_schema::v1::{AgentCapabilities, NewSessionResponse};
    use srava_agent_link::link::Error;
    use srava_agent_link::{
        AgentLink, AgentResponse, ClientNotification, ClientRequest, Event, InitializeResponse,
        Reply, ReplyTo, RequestId, RequestPermissionResponse,
    };

    use super::SessionManager;
    use crate::contract::{
        Action, ChosenSession, Emit, Panel, SessionId, SessionsScreen, Unopened,
    };

    /// An agent link that answers each request at once, from a script.
    #[derive(Default)]
    struct Link {
        replies: Mutex<VecDeque<Reply>>,
        sent: Mutex<Vec<ClientRequest>>,
    }

    impl Link {
        fn will(&self, reply: Reply) {
            self.replies
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(reply);
        }
    }

    impl AgentLink for Link {
        fn start(&self, _: Emit<Event>) {}
        fn request(&self, request: ClientRequest, reply: ReplyTo) {
            self.sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let next = self
                .replies
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .expect("a scripted reply");
            reply(next);
        }
        fn notify(&self, _: ClientNotification) {}
        fn answer(&self, _: RequestId, _: RequestPermissionResponse) {}
    }

    /// Run once, from inside a `show`.
    type Hook = Box<dyn FnOnce() + Send>;

    /// A screen that records every panel, and runs a hook once on the next `show`.
    #[derive(Default)]
    struct Screen {
        panels: Mutex<Vec<Panel>>,
        hook: Mutex<Option<Hook>>,
    }

    impl Screen {
        fn on_next_show(&self, hook: impl FnOnce() + Send + 'static) {
            *self.hook.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(hook));
        }
        fn shown(&self) -> usize {
            self.panels
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len()
        }
    }

    impl SessionsScreen for Screen {
        fn start(&self, _: Emit<Action>) {}
        fn show(&self, panel: Panel) {
            self.panels
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(panel);
            let hook = self
                .hook
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(hook) = hook {
                hook();
            }
        }
    }

    fn opened(id: &str) -> Reply {
        Reply::Answered(Box::new(AgentResponse::NewSessionResponse(
            NewSessionResponse::new(SessionId::new(id)),
        )))
    }

    fn refused(message: &str) -> Reply {
        Reply::Refused(Error::new(-32000, message))
    }

    fn world() -> (Arc<Link>, Arc<Screen>, Arc<SessionManager>) {
        let link = Arc::new(Link::default());
        let screen = Arc::new(Screen::default());
        let manager = SessionManager::new(
            Arc::clone(&link) as Arc<dyn AgentLink>,
            Arc::clone(&screen) as Arc<dyn SessionsScreen>,
            PathBuf::from("/work"),
        );
        (link, screen, manager)
    }

    fn ready() -> Event {
        Event::Ready(Box::new(
            InitializeResponse::new(ProtocolVersion::V1)
                .agent_capabilities(AgentCapabilities::new()),
        ))
    }

    fn recorded<T: Send + 'static>() -> (Arc<Mutex<Vec<T>>>, Emit<T>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&seen);
        (
            seen,
            Arc::new(move |item| {
                into.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(item);
            }),
        )
    }

    #[test]
    fn addressing_a_report_of_an_earlier_wait_is_not_told_once_a_later_wait_began() {
        let (link, screen, manager) = world();
        let (unopened, told) = recorded::<Unopened>();
        manager.unopened(told);
        let (watched, watch) = recorded::<Option<SessionId>>();
        manager.watch(watch);

        // Ready's own session/new is refused: none current, nothing waits.
        link.will(refused("not now"));
        manager.heard(ready());

        // The first wait's session/new is refused; its report is queued
        // behind the panel the ensure showed. That panel's delivery stands
        // in for a second thread: a new prompt ensures again, and its
        // session/new will open `s2`.
        link.will(refused("still not now"));
        link.will(opened("s2"));
        let again: Weak<SessionManager> = Arc::downgrade(&manager);
        screen.on_next_show(move || again.upgrade().expect("alive").ensure());
        manager.ensure();

        assert_eq!(
            *unopened.lock().unwrap_or_else(PoisonError::into_inner),
            Vec::<Unopened>::new(),
            "the first wait's refusal was told after the second wait began",
        );
        assert_eq!(
            watched
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last(),
            Some(&Some(SessionId::new("s2"))),
        );
    }

    #[test]
    fn a_streamed_chunk_does_not_show_the_panel_again() {
        use agent_client_protocol_schema::v1::{
            ContentBlock, ContentChunk, SessionNotification, SessionUpdate,
        };
        let (link, screen, manager) = world();
        link.will(opened("s1"));
        manager.heard(ready());
        let before = screen.shown();

        manager.heard(Event::Updated(Box::new(SessionNotification::new(
            SessionId::new("s1"),
            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("streamed"))),
        ))));

        assert_eq!(screen.shown(), before, "an unchanged panel was shown again");
    }
}
