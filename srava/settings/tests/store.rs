//! The store, through a fake screen.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use srava_settings::{
    Agent, Chord, Edit, Effective, Emit, Field, Folder, Microphone, Modifier, Outcome, Overrides,
    Page, Platform, Refusal, Settings, SettingsScreen, Store, Value, World,
};

struct Screen {
    emit: Mutex<Option<Emit<Edit>>>,
    pages: Mutex<Vec<Page>>,
}

impl SettingsScreen for Screen {
    fn start(&self, emit: Emit<Edit>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }

    fn show(&self, page: Page) {
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(page);
    }
}

fn press(screen: &Screen, edit: Edit) {
    let send = screen
        .emit
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("the store started the screen");
    send(edit);
}

fn last(screen: &Screen) -> Page {
    screen
        .pages
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .last()
        .cloned()
        .expect("a page was shown")
}

fn pages(screen: &Screen) -> usize {
    screen
        .pages
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .len()
}

fn world() -> World {
    World {
        ends: Arc::new(|| 3),
        microphones: Arc::new(|| vec![Microphone::SystemDefault]),
    }
}

fn no_overrides() -> Overrides {
    Overrides::read(|_| None::<OsString>).expect("no overrides")
}

fn store_at(
    platform: Platform,
    path: Option<&Path>,
    overrides: Overrides,
    world: World,
) -> (Arc<Store>, Arc<Screen>) {
    let screen = Arc::new(Screen {
        emit: Mutex::new(None),
        pages: Mutex::new(Vec::new()),
    });
    let store = Store::new(
        platform,
        path.map(Path::to_path_buf),
        overrides,
        screen.clone(),
        world,
    );
    (store, screen)
}

fn store(dir: &Path, overrides: Overrides) -> (Arc<Store>, Arc<Screen>) {
    store_at(
        Platform::Hyprland,
        Some(&dir.join("settings.toml")),
        overrides,
        world(),
    )
}

fn chord(text: &str) -> Chord {
    Chord::parse(Platform::Hyprland, text).expect("a chord")
}

/// A watcher that counts its calls and keeps the last thing it heard.
fn counting(store: &Store) -> (Arc<AtomicUsize>, Arc<Mutex<Option<Effective>>>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let heard = Arc::new(Mutex::new(None));
    let (c, h) = (calls.clone(), heard.clone());
    store.watch(Arc::new(move |now| {
        c.fetch_add(1, Ordering::SeqCst);
        *h.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    }));
    (calls, heard)
}

#[test]
fn a_refused_change_writes_nothing() {
    let dir = tempfile::tempdir().expect("a directory");
    let (_store, screen) = store(dir.path(), no_overrides());
    // The default speak chord on Linux is ctrl+alt.
    press(&screen, Edit::Set(Value::TypeChord(chord("ctrl+alt"))));
    assert_eq!(
        last(&screen).outcome,
        Some(Outcome::Refused(Field::TypeChord, Refusal::SameChords))
    );
    assert!(!dir.path().join("settings.toml").exists());
}

#[test]
fn a_change_is_saved_before_it_is_announced() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("settings.toml");
    let (store, screen) = store(dir.path(), no_overrides());
    let calls = Arc::new(AtomicUsize::new(0));
    let (seen, path) = (calls.clone(), file.clone());
    store.watch(Arc::new(move |now: Effective| {
        let text = fs::read_to_string(&path).expect("the file exists when announced");
        assert!(text.contains("sounds = false"), "{text}");
        assert!(!now.settings.sounds);
        seen.fetch_add(1, Ordering::SeqCst);
    }));
    press(&screen, Edit::Set(Value::Sounds(false)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn an_agent_change_asks_before_ending_sessions() {
    let dir = tempfile::tempdir().expect("a directory");
    let (store, screen) = store(dir.path(), no_overrides());
    let (calls, heard) = counting(&store);

    press(&screen, Edit::Set(Value::Agent(Agent::Codex)));
    assert_eq!(
        last(&screen).outcome,
        Some(Outcome::Ask(Value::Agent(Agent::Codex), 3))
    );
    assert!(!dir.path().join("settings.toml").exists());
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    press(&screen, Edit::Confirm(Value::Agent(Agent::Codex)));
    assert_eq!(last(&screen).outcome, Some(Outcome::Saved(Field::Agent)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(
        heard.as_ref().map(|now| now.settings.agent.clone()),
        Some(Agent::Codex)
    );
}

#[test]
fn an_agent_change_that_ends_no_session_is_saved_without_asking() {
    let dir = tempfile::tempdir().expect("a directory");
    let world = World {
        ends: Arc::new(|| 0),
        microphones: Arc::new(Vec::new),
    };
    let (store, screen) = store_at(
        Platform::Hyprland,
        Some(&dir.path().join("settings.toml")),
        no_overrides(),
        world,
    );
    let (calls, _heard) = counting(&store);

    press(&screen, Edit::Set(Value::Agent(Agent::Codex)));

    assert_eq!(last(&screen).outcome, Some(Outcome::Saved(Field::Agent)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn choosing_the_agent_already_running_asks_nothing() {
    let dir = tempfile::tempdir().expect("a directory");
    let (store, screen) = store(dir.path(), no_overrides());
    let (calls, _heard) = counting(&store);
    press(&screen, Edit::Set(Value::Agent(Agent::Claude)));
    assert_eq!(last(&screen).outcome, Some(Outcome::Saved(Field::Agent)));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn each_edit_answers_with_one_outcome() {
    let dir = tempfile::tempdir().expect("a directory");
    let (_store, screen) = store(dir.path(), no_overrides());
    let edits = [
        Value::SpeakChord(chord("ctrl+super")),
        Value::TypeChord(chord("alt+shift")),
        Value::Agent(Agent::Codex),
        Value::Folder(Some(
            Folder::new(std::env::temp_dir().join("work")).expect("absolute"),
        )),
        Value::Microphone(Microphone::Named {
            id: "id".into(),
            name: "name".into(),
        }),
        Value::Sounds(false),
        Value::LaunchAtLogin(true),
    ];
    for value in edits {
        let before = pages(&screen);
        press(&screen, Edit::Set(value));
        assert_eq!(pages(&screen), before + 1);
        assert!(last(&screen).outcome.is_some());
    }
    // `Open`, `Confirm` and a refusal each get one page too.
    let more = [
        (Edit::Open, false),
        (Edit::Confirm(Value::Agent(Agent::Codex)), true),
        (Edit::Set(Value::TypeChord(chord("ctrl+super"))), true),
    ];
    for (edit, has_outcome) in more {
        let before = pages(&screen);
        press(&screen, edit);
        assert_eq!(pages(&screen), before + 1);
        assert_eq!(last(&screen).outcome.is_some(), has_outcome);
    }
}

#[test]
fn opening_the_page_lists_the_microphones_now() {
    let dir = tempfile::tempdir().expect("a directory");
    let present = Arc::new(Mutex::new(vec![Microphone::SystemDefault]));
    let listing = present.clone();
    let world = World {
        ends: Arc::new(|| 0),
        microphones: Arc::new(move || {
            listing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }),
    };
    let (_store, screen) = store_at(
        Platform::Hyprland,
        Some(&dir.path().join("settings.toml")),
        no_overrides(),
        world,
    );
    press(&screen, Edit::Open);
    let first = last(&screen);
    assert_eq!(first.outcome, None);
    present
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Microphone::Named {
            id: "usb".into(),
            name: "USB".into(),
        });
    press(&screen, Edit::Open);
    assert_ne!(first.choices.microphones, last(&screen).choices.microphones);
    assert_eq!(last(&screen).choices.microphones.len(), 2);
}

#[test]
fn an_overridden_field_is_saved_but_not_applied_this_run() {
    let dir = tempfile::tempdir().expect("a directory");
    let overrides = Overrides::read(|key| (key == "SRAVA_AGENT").then(|| OsString::from("codex")))
        .expect("an override");
    let (store, screen) = store(dir.path(), overrides);
    let (calls, _heard) = counting(&store);

    press(&screen, Edit::Confirm(Value::Agent(Agent::Claude)));

    assert_eq!(last(&screen).outcome, Some(Outcome::Saved(Field::Agent)));
    let text = fs::read_to_string(dir.path().join("settings.toml")).expect("saved");
    assert!(text.contains("agent = \"claude\""), "{text}");
    assert_eq!(store.effective().settings.agent, Agent::Codex);
    assert_eq!(last(&screen).from_env, vec![Field::Agent]);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Choosing another agent while the environment holds it asks nothing.
    press(&screen, Edit::Set(Value::Agent(Agent::Claude)));
    assert_eq!(last(&screen).outcome, Some(Outcome::Saved(Field::Agent)));
}

#[test]
fn a_failed_apply_keeps_the_saved_value_and_says_why() {
    let dir = tempfile::tempdir().expect("a directory");
    let (store, screen) = store(dir.path(), no_overrides());
    press(&screen, Edit::Set(Value::Sounds(false)));
    store.not_applied(Field::Sounds, "no".into());
    assert_eq!(
        last(&screen).outcome,
        Some(Outcome::NotApplied(Field::Sounds, "no".into()))
    );
    assert!(!store.effective().settings.sounds);
}

#[test]
fn with_nowhere_to_keep_settings_every_change_is_refused() {
    let (_store, screen) = store_at(Platform::Hyprland, None, no_overrides(), world());
    press(&screen, Edit::Set(Value::Sounds(false)));
    assert!(matches!(
        last(&screen).outcome,
        Some(Outcome::Refused(Field::Sounds, Refusal::CannotSave(_)))
    ));
}

#[test]
fn the_page_offers_only_chords_this_platform_can_watch() {
    let (_s, linux) = store_at(Platform::Hyprland, None, no_overrides(), world());
    press(&linux, Edit::Open);
    let page = last(&linux);
    assert!(!page.choices.modifiers.contains(&Modifier::Fn));
    assert_eq!(page.choices.chord_size, (2, 2));

    let (_s, mac) = store_at(Platform::Macos, None, no_overrides(), world());
    press(&mac, Edit::Open);
    let page = last(&mac);
    assert!(page.choices.modifiers.contains(&Modifier::Fn));
    assert_eq!(page.choices.chord_size, (1, 4));
    assert_eq!(page.settings, Settings::defaults(Platform::Macos));
}

#[test]
fn a_change_over_a_file_that_fails_check_is_refused_and_leaves_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("settings.toml");
    let mine = "speak = \"ctrl+hyper\" # mine\n";
    fs::write(&file, mine).expect("write");
    let (store, screen) = store(dir.path(), no_overrides());
    let (calls, _heard) = counting(&store);
    press(&screen, Edit::Set(Value::Sounds(false)));
    assert!(matches!(
        last(&screen).outcome,
        Some(Outcome::Refused(Field::Sounds, Refusal::CannotSave(_)))
    ));
    assert_eq!(fs::read_to_string(&file).expect("read"), mine);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(store.effective().settings.sounds);
}

#[test]
fn a_file_that_goes_bad_while_srava_runs_is_not_written_into() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("settings.toml");
    fs::write(&file, "sounds = true\n").expect("write");
    let (_store, screen) = store(dir.path(), no_overrides());
    // A hand edit while the app runs.
    let mine = "sounds = 3 # oops\n";
    fs::write(&file, mine).expect("write");

    press(&screen, Edit::Set(Value::LaunchAtLogin(true)));

    assert!(matches!(
        last(&screen).outcome,
        Some(Outcome::Refused(
            Field::LaunchAtLogin,
            Refusal::CannotSave(_)
        ))
    ));
    assert_eq!(fs::read_to_string(&file).expect("read"), mine);
}

#[test]
fn the_login_choice_is_the_persons_only_when_a_file_that_reads_names_it() {
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("settings.toml");
    let (missing, _) = store(dir.path(), no_overrides());
    assert_eq!(
        missing.saved_login(),
        None,
        "a file not there yet says nothing"
    );

    fs::write(&file, "sounds = false\n").expect("write");
    let (unnamed, _) = store(dir.path(), no_overrides());
    assert_eq!(unnamed.saved_login(), None, "the key is not there");

    fs::write(&file, "launch_at_login = true\n").expect("write");
    let (named, _) = store(dir.path(), no_overrides());
    assert_eq!(named.saved_login(), Some(true));

    fs::write(&file, "launch_at_login = false\n").expect("write");
    let (off, _) = store(dir.path(), no_overrides());
    assert_eq!(off.saved_login(), Some(false), "off is a word too");

    fs::write(&file, "launch_at_login = true\nsounds = 3\n").expect("write");
    let (unread, _) = store(dir.path(), no_overrides());
    assert_eq!(unread.saved_login(), None, "a file that does not read");

    let (nowhere, _) = store_at(Platform::Hyprland, None, no_overrides(), world());
    assert_eq!(nowhere.saved_login(), None);
}

#[test]
fn the_microphones_are_listed_when_the_page_opens_and_not_after_each_edit() {
    let dir = tempfile::tempdir().expect("a directory");
    let listed = Arc::new(AtomicUsize::new(0));
    let counter = listed.clone();
    let world = World {
        ends: Arc::new(|| 0),
        microphones: Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            vec![Microphone::SystemDefault]
        }),
    };
    let (_store, screen) = store_at(
        Platform::Hyprland,
        Some(&dir.path().join("settings.toml")),
        no_overrides(),
        world,
    );
    press(&screen, Edit::Open);
    press(&screen, Edit::Set(Value::Sounds(false)));
    press(&screen, Edit::Set(Value::Sounds(true)));
    assert_eq!(listed.load(Ordering::SeqCst), 1);
    assert_eq!(
        last(&screen).choices.microphones,
        vec![Microphone::SystemDefault]
    );
}

#[test]
fn a_watcher_told_of_an_older_save_after_a_newer_one_still_ends_on_the_latest() {
    let dir = tempfile::tempdir().expect("a directory");
    let (store, screen) = store(dir.path(), no_overrides());
    // The first save's announcement is still going round when a second
    // save is made and announced from inside it.
    let nested = Arc::new(AtomicUsize::new(0));
    let (again, inside) = (screen.clone(), nested.clone());
    store.watch(Arc::new(move |_| {
        if inside.fetch_add(1, Ordering::SeqCst) == 0 {
            press(&again, Edit::Set(Value::LaunchAtLogin(true)));
        }
    }));
    let (_calls, heard) = counting(&store);
    press(&screen, Edit::Set(Value::Sounds(false)));
    let last_heard = heard
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("heard");
    assert_eq!(last_heard, store.effective());
    assert!(last_heard.settings.launch_at_login && !last_heard.settings.sounds);
}

#[test]
fn the_screen_does_not_keep_the_store_alive() {
    let dir = tempfile::tempdir().expect("a directory");
    let (store, screen) = store(dir.path(), no_overrides());
    let weak = Arc::downgrade(&store);
    drop(store);
    assert!(
        weak.upgrade().is_none(),
        "the screen's callback holds the store"
    );
    // An edit sent to a store that is gone is dropped, not run.
    press(&screen, Edit::Open);
    assert_eq!(pages(&screen), 0);
}

/// A screen that asks the store from inside `show`.
struct Asking {
    store: Mutex<Option<Arc<Store>>>,
    emit: Mutex<Option<Emit<Edit>>>,
    asked: AtomicUsize,
}

impl SettingsScreen for Asking {
    fn start(&self, emit: Emit<Edit>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
    }

    fn show(&self, _page: Page) {
        if let Some(store) = self
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            // A lock held across `show` would wait on itself here.
            let _ = store.effective();
            self.asked.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[test]
fn a_screen_shown_a_page_may_ask_the_store_while_it_is_shown() {
    let dir = tempfile::tempdir().expect("a directory");
    let screen = Arc::new(Asking {
        store: Mutex::new(None),
        emit: Mutex::new(None),
        asked: AtomicUsize::new(0),
    });
    let store = Store::new(
        Platform::Hyprland,
        Some(dir.path().join("settings.toml")),
        no_overrides(),
        screen.clone(),
        world(),
    );
    *screen.store.lock().unwrap_or_else(PoisonError::into_inner) = Some(store);
    let send = screen
        .emit
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .expect("started");
    send(Edit::Set(Value::Sounds(false)));
    assert_eq!(screen.asked.load(Ordering::SeqCst), 1);
    // The screen holds the store and the store the screen; break the cycle.
    *screen.store.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
