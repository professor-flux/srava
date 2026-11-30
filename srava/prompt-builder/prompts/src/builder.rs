//! The one part that touches the world: holds the state under one lock,
//! calls the ports, shows what changed, and hands prompts on. It decides
//! nothing; every rule is in `gesture`, `drawing`, `prompt` or `showing`
//! (`prompt-builder/docs/conventions.md`, Where things go).
//!
//! What a step causes is queued under the lock and done, in order, by one
//! caller at a time with no lock held. A port may then report from inside
//! the call that started it.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time;

use crate::contract::{
    Capture, ChatScreen, Chord, Clock, Drawing, Emit, Field, Grants, Listening, ListeningScreen,
    Permission, PermissionScreen, Pointer, PointingScreen, Prompt, Prompts, Sounds, Speech,
    TypingScreen,
};
use crate::gesture::{Effect, Input, State, step};
use crate::showing::{Shown, shown};

/// The ports that meet the world.
pub struct World {
    pub chord: Arc<dyn Chord>,
    pub capture: Arc<dyn Capture>,
    pub speech: Arc<dyn Speech>,
    pub pointer: Arc<dyn Pointer>,
    pub clock: Arc<dyn Clock>,
    pub grants: Arc<dyn Grants>,
}

/// The ports that meet a person.
pub struct Person {
    pub listening: Arc<dyn ListeningScreen>,
    pub typing: Arc<dyn TypingScreen>,
    pub chat: Arc<dyn ChatScreen>,
    pub pointing: Arc<dyn PointingScreen>,
    pub permission: Arc<dyn PermissionScreen>,
    pub sounds: Arc<dyn Sounds>,
}

impl fmt::Debug for World {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("World")
    }
}
impl fmt::Debug for Person {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Person")
    }
}

pub struct PromptBuilder {
    world: World,
    person: Person,
    /// Itself, for the callbacks it hands out: one held strongly would keep
    /// it alive from inside the ports it owns.
    this: Weak<Self>,
    inner: Mutex<Inner>,
}

struct Inner {
    state: State,
    queue: VecDeque<Job>,
    draining: bool,
    /// What each screen was last shown, so it is shown only what changed.
    shown: Option<Shown>,
    listener: Option<Emit<Prompt>>,
    /// A prompt sealed before `start` is called, oldest first.
    held: Vec<(u64, Prompt)>,
    epoch: time::Instant,
}

enum Job {
    Do(Effect),
    Listening(Listening),
    Field(Field),
    Drawing(Drawing),
    Lacking(Vec<Permission>),
}

impl fmt::Debug for PromptBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PromptBuilder").finish_non_exhaustive()
    }
}

impl PromptBuilder {
    /// Starts the chord, the chat and the permission screen, and shows each
    /// screen its first value.
    pub fn new(world: World, person: Person) -> Arc<Self> {
        let builder = Arc::new_cyclic(|this| Self {
            world,
            person,
            this: this.clone(),
            inner: Mutex::new(Inner {
                state: State::default(),
                queue: VecDeque::new(),
                draining: false,
                shown: None,
                listener: None,
                held: Vec::new(),
                epoch: time::Instant::now(),
            }),
        });
        builder.world.chord.start(builder.input(Input::Press));
        builder.person.chat.start(builder.input(Input::Chatted));
        builder.person.permission.start(builder.input(Input::Grant));
        builder.show_changes();
        builder.drain();
        builder
    }

    /// An `Emit` that steps what it is given, if the builder is still alive.
    fn input<T: 'static>(&self, wrap: impl Fn(T) -> Input + Send + Sync + 'static) -> Emit<T> {
        let this = self.this.clone();
        Arc::new(move |t| {
            if let Some(this) = this.upgrade() {
                this.take(wrap(t));
            }
        })
    }

    fn take(&self, input: Input) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let effects = step(&mut inner.state, input);
            inner.queue.extend(effects.into_iter().map(Job::Do));
        }
        self.show_changes();
        self.drain();
    }

    /// Queues a show for each screen whose value changed. Comparing is
    /// mechanical, not a rule: a screen shown the same value twice would
    /// redraw for nothing (a pointer move would scroll the panel's bars).
    fn show_changes(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let now = shown(&inner.state);
        let before = inner.shown.take();
        let mut jobs = Vec::new();
        if before.as_ref().is_none_or(|b| b.listening != now.listening) {
            jobs.push(Job::Listening(now.listening.clone()));
        }
        if before.as_ref().is_none_or(|b| b.field != now.field) {
            jobs.push(Job::Field(now.field.clone()));
        }
        if before.as_ref().is_none_or(|b| b.drawing != now.drawing) {
            jobs.push(Job::Drawing(now.drawing.clone()));
        }
        if before
            .as_ref()
            .is_none_or(|b| b.lacking != now.lacking || b.found != now.found)
        {
            jobs.push(Job::Lacking(now.lacking.clone()));
        }
        inner.queue.extend(jobs);
        inner.shown = Some(now);
    }

    /// Does the queue unless another caller already is: that one will do
    /// what was just queued, in order.
    fn drain(&self) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.draining {
                return;
            }
            inner.draining = true;
        }
        loop {
            let job = {
                let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(job) = inner.queue.pop_front() else {
                    inner.draining = false;
                    return;
                };
                job
            };
            self.run(job);
        }
    }

    fn run(&self, job: Job) {
        match job {
            Job::Do(effect) => self.effect(effect),
            Job::Listening(v) => self.person.listening.show(v),
            Job::Field(v) => self.person.typing.show(v),
            Job::Drawing(v) => self.person.pointing.show(v),
            Job::Lacking(v) => self.person.permission.show(v),
        }
    }

    fn effect(&self, effect: Effect) {
        match effect {
            Effect::Take(id) => self
                .world
                .capture
                .take(self.input(move |t| Input::Taken(id, t))),
            Effect::StartSpeech(id) => {
                self.world
                    .speech
                    .start(self.input(move |h| Input::Heard(id, h)));
            }
            Effect::StopSpeech => self.world.speech.stop(),
            Effect::StartTyping(id) => self
                .person
                .typing
                .start(self.input(move |t| Input::Typed(id, t))),
            Effect::WatchPointer(id) => {
                let epoch = self
                    .inner
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .epoch;
                let this = self.this.clone();
                self.world.pointer.watch(Arc::new(move |p| {
                    if let Some(this) = this.upgrade() {
                        let tick = u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX);
                        this.take(Input::Moved(id, p, tick));
                    }
                }));
            }
            Effect::StopPointer => self.world.pointer.stop(),
            Effect::After(id, wait, duration) => {
                self.world
                    .clock
                    .after(duration, self.input(move |()| Input::Elapsed(id, wait)));
            }
            Effect::Crop(seq, mark, image, region) => {
                self.world.capture.crop(
                    image,
                    region,
                    self.input(move |c| Input::Cropped(seq, mark, c)),
                );
            }
            Effect::Play(moment) => self.person.sounds.play(moment),
            Effect::OpenSettings(permission) => self.world.grants.open(permission),
            Effect::Prompt(seq, prompt) => {
                let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(listener) = inner.listener.clone() {
                    drop(inner);
                    tracing::debug!(prompt = seq, "a gesture sealed into a prompt");
                    listener(prompt);
                } else {
                    tracing::debug!(prompt = seq, "a prompt is held until prompts are started");
                    inner.held.push((seq, prompt));
                }
            }
        }
    }
}

impl Prompts for PromptBuilder {
    /// Hands on every prompt built before it, in the order sealed, then
    /// each as it is built.
    fn start(&self, listener: Emit<Prompt>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            inner.listener = Some(listener);
            // At the front, oldest first: a held prompt was sealed before
            // any prompt still queued behind it.
            let held = std::mem::take(&mut inner.held);
            for (seq, prompt) in held.into_iter().rev() {
                inner.queue.push_front(Job::Do(Effect::Prompt(seq, prompt)));
            }
        }
        self.drain();
    }
}
