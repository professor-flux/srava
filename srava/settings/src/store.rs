//! The store: the settings a run works with, changed through the screen.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::file::names;
use crate::{
    Agent, Choices, Edit, Effective, Emit, Field, Loaded, Microphone, Outcome, Overrides, Page,
    Platform, Refusal, Settings, SettingsScreen, Value, World, effective, load, save,
};

/// Settings, kept in a file and changed through one screen.
pub struct Store {
    platform: Platform,
    /// Where the settings are kept, or why they cannot be.
    keeping: Keeping,
    overrides: Overrides,
    /// Whether the file held `launch_at_login` when it was read.
    login_named: bool,
    screen: Arc<dyn SettingsScreen>,
    world: World,
    inner: Mutex<Inner>,
    watchers: Mutex<Vec<Emit<Effective>>>,
    /// The microphones listed when the page was last opened.
    microphones: Mutex<Vec<Microphone>>,
}

/// Whether changes can be written, decided once when the file is read.
enum Keeping {
    /// The file reads, or is not there yet.
    At(PathBuf),
    /// The file exists and does not read; it is never written over.
    Unreadable,
    /// There is no config directory.
    Nowhere,
}

struct Inner {
    /// What the file holds (or the defaults), without the overrides.
    stored: Settings,
    effective: Effective,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("platform", &self.platform)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// Reads the file at `path` (none: there is nowhere to keep settings) and
    /// starts the screen.
    pub fn new(
        platform: Platform,
        path: Option<PathBuf>,
        overrides: Overrides,
        screen: Arc<dyn SettingsScreen>,
        world: World,
    ) -> Arc<Self> {
        let (stored, keeping) = match path {
            None => (Settings::defaults(platform), Keeping::Nowhere),
            Some(path) => match load(platform, &path) {
                Loaded::Read(settings) => (settings, Keeping::At(path)),
                Loaded::Unreadable(why) => {
                    tracing::warn!(%why, "settings did not read; running on the defaults");
                    (Settings::defaults(platform), Keeping::Unreadable)
                }
                Loaded::Missing => (Settings::defaults(platform), Keeping::At(path)),
            },
        };
        let login_named = match &keeping {
            Keeping::At(path) => names(path, Field::LaunchAtLogin),
            Keeping::Unreadable | Keeping::Nowhere => false,
        };
        let effective = effective(&stored, &overrides);
        let store = Arc::new(Self {
            platform,
            keeping,
            overrides,
            login_named,
            screen,
            world,
            inner: Mutex::new(Inner { stored, effective }),
            watchers: Mutex::new(Vec::new()),
            microphones: Mutex::new(Vec::new()),
        });
        let this: Weak<Self> = Arc::downgrade(&store);
        store.screen.start(Arc::new(move |edit| {
            if let Some(this) = this.upgrade() {
                this.edit(edit);
            }
        }));
        store
    }

    /// The settings this run works with.
    #[must_use]
    pub fn effective(&self) -> Effective {
        self.lock().effective.clone()
    }

    /// The person's own word on starting at login: the stored value, when a
    /// file that reads named `launch_at_login` at start. None when the file
    /// is missing, does not read, lacks the key, or there is nowhere to keep
    /// one; the value is then the default, not their choice.
    #[must_use]
    pub fn saved_login(&self) -> Option<bool> {
        self.login_named.then(|| self.lock().stored.launch_at_login)
    }

    /// `emit` hears the effective settings after each change that alters them
    /// has been saved.
    pub fn watch(&self, emit: Emit<Effective>) {
        self.watchers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(emit);
    }

    /// The caller could not apply `field`; the value stays saved and the page
    /// says why.
    pub fn not_applied(&self, field: Field, why: String) {
        self.show(Some(Outcome::NotApplied(field, why)));
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn edit(&self, edit: Edit) {
        match edit {
            Edit::Open => self.open(),
            Edit::Set(Value::Agent(agent)) if self.would_replace(&agent) => {
                // Asked only when there is something to lose.
                let ends = (self.world.ends)();
                if ends > 0 {
                    self.show(Some(Outcome::Ask(Value::Agent(agent), ends)));
                } else {
                    self.change(&Value::Agent(agent));
                }
            }
            Edit::Set(value) | Edit::Confirm(value) => self.change(&value),
        }
    }

    /// Whether `agent` would replace the running one: it differs, and the
    /// environment does not hold the agent for this run.
    fn would_replace(&self, agent: &Agent) -> bool {
        let inner = self.lock();
        inner.effective.settings.agent != *agent
            && !inner.effective.from_env.contains(&Field::Agent)
    }

    fn change(&self, value: &Value) {
        let field = value.field();
        match self.save(value) {
            Err(refusal) => self.show(Some(Outcome::Refused(field, refusal))),
            Ok(changed) => {
                self.show(Some(Outcome::Saved(field)));
                if changed {
                    let watchers = self
                        .watchers
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone();
                    // Each watcher hears the settings as they are when it is
                    // told, not as this save left them: a save racing this one
                    // is announced at some point too, so the last thing any
                    // watcher hears is the latest.
                    for watcher in watchers {
                        watcher(self.effective());
                    }
                }
            }
        }
    }

    /// Checks and writes `value`, then takes it in. Whether the effective
    /// settings now differ from before.
    fn save(&self, value: &Value) -> Result<bool, Refusal> {
        let path = match &self.keeping {
            Keeping::At(path) => path,
            Keeping::Unreadable => {
                return Err(Refusal::CannotSave(
                    "the file does not read; fix or remove it".into(),
                ));
            }
            Keeping::Nowhere => {
                return Err(Refusal::CannotSave("no place to keep settings".into()));
            }
        };
        let mut inner = self.lock();
        let next = inner
            .stored
            .with(value.clone())
            .map_err(|(_, refusal)| refusal)?;
        save(self.platform, path, value)?;
        let now = effective(&next, &self.overrides);
        inner.stored = next;
        let changed = now != inner.effective;
        inner.effective = now;
        Ok(changed)
    }

    /// The page was opened: the one time the microphones are listed afresh.
    fn open(&self) {
        let listed = (self.world.microphones)();
        *self
            .microphones
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = listed;
        self.show(None);
    }

    fn show(&self, outcome: Option<Outcome>) {
        let now = self.effective();
        let choices = Choices {
            modifiers: self.platform.modifiers().to_vec(),
            chord_size: self.platform.chord_size(),
            microphones: self
                .microphones
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        };
        self.screen.show(Page {
            settings: now.settings,
            from_env: now.from_env,
            choices,
            outcome,
        });
    }
}
