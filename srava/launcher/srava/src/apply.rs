//! Applying a setting the person changed to the srava that is running
//! (`launcher/docs/design.md` §3, Connecting): each field of `Settings`
//! that differs is handed to the part that acts on it, and one that cannot
//! be applied is reported to the settings page while the saved value stays.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use srava_connect::{Live, Mute, Rechord, Repointer};
use srava_prompt_builder::{Chord, Pointer};
use srava_settings::{Chords, Effective, Field, LoginItem, Microphone, Overrides, Settings, Store};
use srava_speech::Cpal;

use crate::agent::Agents;
use crate::configuration;

/// What a platform builds for a pair of chords: the chord, and the pointer
/// when the chord is also one (macOS's helper watches both).
pub(crate) struct Built {
    pub(crate) chord: Arc<dyn Chord>,
    pub(crate) pointer: Option<Arc<dyn Pointer>>,
}

/// The platform's way to watch a pair of chords the first time. It touches
/// the world (macOS spawns a helper for each, Hyprland registers its binds),
/// and says why when it cannot.
pub(crate) type BuildChords = fn(&Chords) -> Result<Built, String>;

/// What watching a pair of chords the person picked came to.
pub(crate) enum Rebound {
    /// New parts watch the new keys; the old ones are stopped (macOS: a
    /// helper for each chord).
    #[cfg_attr(
        not(any(target_os = "macos", test)),
        expect(dead_code, reason = "only macOS swaps the chord for a new one")
    )]
    Replaced(Built),
    /// The chord already running watches the new keys as well (Hyprland: only
    /// its binds change, and the portal session stays).
    #[cfg_attr(
        not(any(target_os = "linux", test)),
        expect(dead_code, reason = "only Hyprland keeps its chord")
    )]
    Kept,
}

/// The platform's way to change which keys are watched while srava runs.
pub(crate) type RebindChords = fn(&Chords) -> Result<Rebound, String>;

/// What applying a change acts on.
#[derive(Clone)]
pub(crate) struct Ports {
    pub(crate) store: Arc<Store>,
    pub(crate) live: Arc<Live>,
    pub(crate) agents: Arc<Agents>,
    pub(crate) rechord: Arc<Rechord>,
    pub(crate) repointer: Arc<Repointer>,
    pub(crate) sounds: Arc<Mute>,
    pub(crate) cpal: Arc<Cpal>,
    pub(crate) login: Arc<dyn LoginItem>,
    pub(crate) chords: RebindChords,
    pub(crate) overrides: Overrides,
    /// Where srava was started and the person's home, read once at start:
    /// `directory`'s fallbacks.
    pub(crate) started: Option<PathBuf>,
    pub(crate) home: Option<PathBuf>,
}

/// Everything that must live for the whole run, and the settings applied
/// now. Every connection the components have is weak, so nothing else
/// keeps them alive once `start` returns; nothing here is dropped while
/// srava runs.
pub(crate) struct Held {
    pub(crate) ports: Ports,
    pub(crate) applied: Settings,
}

/// The id a microphone is chosen by, or none for the system default.
pub(crate) fn microphone_id(microphone: &Microphone) -> Option<String> {
    match microphone {
        Microphone::SystemDefault => None,
        Microphone::Named { id, .. } => Some(id.clone()),
    }
}

/// Makes srava start (or not) at login, once, when the system disagrees
/// with the saved setting: the file is the truth. A failure is logged and
/// srava runs on. When no file that reads names it (`Store::saved_login` is
/// none), the value is the default and not the person's word, so the system
/// is left as it is.
pub(crate) fn sync_login(login: &dyn LoginItem, saved: Option<bool>) {
    let Some(wanted) = saved else {
        tracing::info!(
            "the settings file does not name it; whether srava starts at login is left as it is"
        );
        return;
    };
    match login.enabled() {
        Ok(now) if now == wanted => {}
        Ok(_) => {
            if let Err(why) = login.set(wanted) {
                tracing::warn!(%why, "srava could not change whether it starts at login");
            }
        }
        Err(why) => tracing::warn!(%why, "srava could not tell whether it starts at login"),
    }
}

/// Applies what changed between the settings applied now and `next`.
pub(crate) fn apply(held: &Mutex<Option<Held>>, next: &Effective) {
    let (ports, previous) = {
        let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(held) = held.as_mut() else {
            return;
        };
        let previous = std::mem::replace(&mut held.applied, next.settings.clone());
        (held.ports.clone(), previous)
    };
    ports.apply(&previous, next);
}

impl Ports {
    /// Applies each field that differs, with no lock held: each acts on
    /// components that report to screens.
    pub(crate) fn apply(&self, previous: &Settings, next: &Effective) {
        let fields = previous.changed(&next.settings);
        for &field in &fields {
            // Both chords are built together, under the first of them.
            if field == Field::TypeChord && fields.contains(&Field::SpeakChord) {
                continue;
            }
            if let Err(why) = self.apply_one(field, next) {
                tracing::warn!(?field, %why, "a setting could not be applied");
                self.store.not_applied(field, why);
            }
        }
    }

    fn apply_one(&self, field: Field, next: &Effective) -> Result<(), String> {
        let settings = &next.settings;
        match field {
            Field::SpeakChord | Field::TypeChord => {
                if let Rebound::Replaced(built) = (self.chords)(&settings.chords)? {
                    self.rechord.replace(built.chord);
                    if let Some(pointer) = built.pointer {
                        self.repointer.replace(pointer);
                    }
                }
            }
            Field::Agent => self
                .agents
                .switch(settings.agent.name())
                .map_err(|e| format!("the agent could not be started: {}", e.kind()))?,
            Field::Folder => self.live.directory(configuration::directory(
                crate::chosen_folder(next, &self.overrides),
                self.started.clone(),
                self.home.clone(),
            )),
            Field::Microphone => self.cpal.choose(microphone_id(&settings.microphone)),
            Field::Sounds => self.sounds.set(settings.sounds),
            Field::LaunchAtLogin => self.login.set(settings.launch_at_login)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use srava_prompt_builder::{
        DisplayPoints, Emit, Moment, Point, Press, Prompt, Prompts, Sounds,
    };
    use srava_session_manager::{Panel, SessionsScreen};
    use srava_settings::{
        Chord as KeyChord, Edit, Emit as SettingsEmit, Outcome, Page, Platform, SettingsScreen,
        World,
    };
    use srava_turn_view::{Question, QuestionScreen, Turn, TurnScreen};

    use super::*;

    const PLATFORM: Platform = Platform::Hyprland;

    /// A name the command-line parser refuses: no agent is started.
    const NOT_A_COMMAND: &str = "\"unterminated";

    #[derive(Default)]
    struct Pages(Mutex<Vec<Page>>);

    impl Pages {
        fn outcome(&self) -> Option<Outcome> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last()
                .and_then(|page| page.outcome.clone())
        }
    }

    impl SettingsScreen for Pages {
        fn start(&self, _: SettingsEmit<Edit>) {}
        fn show(&self, page: Page) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(page);
        }
    }

    /// Every screen and Prompt Builder, showing and sending nothing.
    struct Idle;

    impl SessionsScreen for Idle {
        fn start(&self, _: srava_session_manager::Emit<srava_session_manager::Action>) {}
        fn show(&self, _: Panel) {}
    }
    impl TurnScreen for Idle {
        fn show(&self, _: Vec<Turn>) {}
    }
    impl QuestionScreen for Idle {
        fn start(&self, _: srava_turn_view::Emit<srava_turn_view::Action>) {}
        fn show(&self, _: Vec<Question>) {}
    }
    impl Prompts for Idle {
        fn start(&self, _: Emit<Prompt>) {}
    }

    #[derive(Default)]
    struct Counting {
        starts: AtomicUsize,
        stops: AtomicUsize,
    }
    impl Chord for Counting {
        fn start(&self, _: Emit<Press>) {
            self.starts.fetch_add(1, Ordering::SeqCst);
        }
        fn stop(&self) {
            self.stops.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct NoPointer;
    impl Pointer for NoPointer {
        fn watch(&self, _: Emit<Point<DisplayPoints>>) {}
        fn stop(&self) {}
    }

    struct Silent;
    impl Sounds for Silent {
        fn play(&self, _: Moment) {}
    }

    struct Login {
        now: bool,
        refuses: bool,
        sets: Mutex<Vec<bool>>,
    }
    impl Login {
        fn new(now: bool, refuses: bool) -> Arc<Self> {
            Arc::new(Self {
                now,
                refuses,
                sets: Mutex::new(Vec::new()),
            })
        }
        fn sets(&self) -> Vec<bool> {
            self.sets
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }
    impl LoginItem for Login {
        fn set(&self, on: bool) -> Result<(), String> {
            self.sets
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(on);
            if self.refuses {
                Err("the system said no".into())
            } else {
                Ok(())
            }
        }
        fn enabled(&self) -> Result<bool, String> {
            Ok(self.now)
        }
    }

    fn refused(_: &Chords) -> Result<Rebound, String> {
        Err("no such key".into())
    }

    static BUILT: AtomicUsize = AtomicUsize::new(0);
    #[expect(
        clippy::unnecessary_wraps,
        reason = "it stands in for a `RebindChords`, which can fail"
    )]
    fn built(_: &Chords) -> Result<Rebound, String> {
        BUILT.fetch_add(1, Ordering::SeqCst);
        Ok(Rebound::Replaced(Built {
            chord: Arc::new(Counting::default()),
            pointer: None,
        }))
    }

    static KEPT: AtomicUsize = AtomicUsize::new(0);
    #[expect(
        clippy::unnecessary_wraps,
        reason = "it stands in for a `RebindChords`, which can fail"
    )]
    fn kept(_: &Chords) -> Result<Rebound, String> {
        KEPT.fetch_add(1, Ordering::SeqCst);
        Ok(Rebound::Kept)
    }

    struct Running {
        ports: Ports,
        pages: Arc<Pages>,
        first: Arc<Counting>,
    }

    fn running(login: Arc<Login>, chords: RebindChords) -> Running {
        let pages = Arc::new(Pages::default());
        let overrides = Overrides {
            agent: None,
            folder: None,
        };
        let store = Store::new(
            PLATFORM,
            None,
            overrides.clone(),
            Arc::clone(&pages) as Arc<dyn SettingsScreen>,
            World {
                ends: Arc::new(|| 0),
                microphones: Arc::new(Vec::new),
            },
        );
        let live = Arc::new(Live::new(srava_connect::Template {
            directory: PathBuf::from("/work"),
            sessions: Arc::new(Idle),
            cards: Arc::new(Idle),
            questions: Arc::new(Idle),
            prompts: Arc::new(Idle),
        }));
        let agents = Agents::start(Arc::clone(&live), NOT_A_COMMAND).expect("a thread");
        let first = Arc::new(Counting::default());
        Running {
            ports: Ports {
                store,
                live,
                agents,
                rechord: Rechord::new(Arc::clone(&first) as Arc<dyn Chord>),
                repointer: Repointer::new(Arc::new(NoPointer)),
                sounds: Mute::new(Arc::new(Silent), true),
                cpal: Arc::new(Cpal::new()),
                login,
                chords,
                overrides,
                started: None,
                home: None,
            },
            pages,
            first,
        }
    }

    fn changed(change: impl FnOnce(&mut Settings)) -> (Settings, Effective) {
        let before = Settings::defaults(PLATFORM);
        let mut after = before.clone();
        change(&mut after);
        let effective = Effective {
            settings: after,
            from_env: Vec::new(),
        };
        (before, effective)
    }

    fn chords(speak: &str, write: &str) -> Chords {
        Chords::new(
            KeyChord::parse(PLATFORM, speak).expect("a chord"),
            KeyChord::parse(PLATFORM, write).expect("a chord"),
        )
        .expect("two chords")
    }

    #[test]
    fn a_change_that_cannot_be_applied_is_told_to_the_page_and_the_rest_still_apply() {
        // The chord comes before the sounds in `Field` order, so a chord that
        // fails must not keep the sounds change from applying after it.
        let run = running(Login::new(false, false), refused);
        let (before, after) = changed(|s| {
            s.chords = chords("ctrl+super", "alt+super");
            s.sounds = false;
        });

        run.ports.apply(&before, &after);

        assert_eq!(
            run.pages.outcome(),
            Some(Outcome::NotApplied(Field::SpeakChord, "no such key".into()))
        );
        assert!(!run.ports.sounds.is_on(), "the sounds change was dropped");
    }

    #[test]
    fn a_setting_the_system_refuses_is_told_to_the_page() {
        let run = running(Login::new(false, true), refused);
        let (before, after) = changed(|s| s.launch_at_login = true);

        run.ports.apply(&before, &after);

        assert_eq!(
            run.pages.outcome(),
            Some(Outcome::NotApplied(
                Field::LaunchAtLogin,
                "the system said no".into()
            ))
        );
    }

    #[test]
    fn a_chord_that_cannot_be_watched_leaves_the_old_one_running() {
        let run = running(Login::new(false, false), refused);
        let (before, after) = changed(|s| s.chords = chords("ctrl+super", "ctrl+shift"));

        run.ports.apply(&before, &after);

        assert_eq!(run.first.stops.load(Ordering::SeqCst), 0);
        assert_eq!(
            run.pages.outcome(),
            Some(Outcome::NotApplied(Field::SpeakChord, "no such key".into()))
        );
    }

    #[test]
    fn two_chords_changed_together_are_built_once() {
        let run = running(Login::new(false, false), built);
        let (before, after) = changed(|s| s.chords = chords("ctrl+super", "alt+super"));

        run.ports.apply(&before, &after);

        assert_eq!(BUILT.load(Ordering::SeqCst), 1);
        assert_eq!(run.first.stops.load(Ordering::SeqCst), 1);
        assert_eq!(run.pages.outcome(), None, "nothing was refused");
    }

    #[test]
    fn a_chord_change_that_keeps_the_running_chord_does_not_stop_or_start_it() {
        let run = running(Login::new(false, false), kept);
        run.ports.rechord.start(Arc::new(|_| {}));
        assert_eq!(run.first.starts.load(Ordering::SeqCst), 1);
        let (before, after) = changed(|s| s.chords = chords("ctrl+super", "alt+super"));

        run.ports.apply(&before, &after);

        assert_eq!(KEPT.load(Ordering::SeqCst), 1, "the keys were rebound");
        assert_eq!(run.first.starts.load(Ordering::SeqCst), 1);
        assert_eq!(run.first.stops.load(Ordering::SeqCst), 0);
        assert_eq!(run.pages.outcome(), None, "nothing was refused");
    }

    #[test]
    fn a_setting_unchanged_is_applied_to_nothing() {
        let login = Login::new(false, false);
        let run = running(Arc::clone(&login), refused);
        let (before, after) = changed(|_| {});

        run.ports.apply(&before, &after);

        assert!(login.sets().is_empty());
        assert_eq!(run.pages.outcome(), None);
        assert_eq!(run.first.stops.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn the_saved_login_choice_is_set_once_when_the_system_disagrees() {
        let disagrees = Login::new(false, false);
        sync_login(&*disagrees, Some(true));
        assert_eq!(disagrees.sets(), vec![true]);

        let agrees = Login::new(true, false);
        sync_login(&*agrees, Some(true));
        assert!(agrees.sets().is_empty(), "the system already agreed");

        let refuses = Login::new(false, true);
        sync_login(&*refuses, Some(true));
        assert_eq!(refuses.sets(), vec![true], "tried once, and went on");
    }

    #[test]
    fn the_login_item_is_left_alone_unless_a_file_that_reads_names_it() {
        // The default says "off"; the person may have turned it on in a file
        // that has a typo, or in a login item of their own. The system's
        // setting is theirs until a file that reads says otherwise.
        let on = Login::new(true, false);
        sync_login(&*on, None);
        assert!(on.sets().is_empty(), "the login item was changed");
    }

    #[test]
    fn a_microphone_is_chosen_by_its_id_and_the_default_by_none() {
        assert_eq!(microphone_id(&Microphone::SystemDefault), None);
        assert_eq!(
            microphone_id(&Microphone::Named {
                id: "alsa:1".into(),
                name: "Desk".into()
            }),
            Some("alsa:1".into())
        );
    }
}
