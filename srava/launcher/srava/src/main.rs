//! Launcher's main (`launcher/docs/design.md` §3, Life): build the
//! platform's parts once, hand them to `srava_connect::Live`, start the
//! agent, and apply each setting a person changes.
//!
//! Connecting is `srava-connect`'s. This crate is the one place that knows
//! which adapters exist, and it is the only place that installs a
//! diagnostics subscriber.
//!
//! The order is forced by what owns the main thread. The surfaces do, because
//! the toolkit does and `AppKit` admits no other, so everything else is
//! constructed inside the callback the shell runs once its windows are real.

#![forbid(unsafe_code)]

#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux")),
    expect(dead_code, reason = "only a platform with a crate runs an agent")
)]
mod agent;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod apply;
#[cfg(target_os = "macos")]
mod chime;
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux", test)),
    expect(
        dead_code,
        reason = "only a platform with a crate builds Prompt Builder"
    )
)]
mod clock;
mod configuration;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod edits;
mod instance;
mod logging;

use std::process::ExitCode;

// Assembling the ports is the platform's half of this file, and there are
// two platforms with a crate. On any other target `start` refuses before it
// builds anything, so these would be carried unused.
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::sync::Arc;

#[cfg(any(target_os = "macos", target_os = "linux"))]
use anyhow::Context as _;

/// The platform crate supplying the chord and the capture, or `None` where
/// there is not one yet.
///
/// Those two are the whole of what a platform adds: the utterance is shared
/// and so are the surfaces, which is why a platform crate holds only the
/// pair (and the sounds, which decide nothing).
///
/// This becomes a `compile_error!` on the day every target srava ships for
/// has a crate. It cannot be one now without making the workspace unbuildable
/// on a machine that is perfectly good for working on the core.
#[cfg(target_os = "macos")]
const PLATFORM: Option<&str> = Some("macos");

#[cfg(target_os = "linux")]
const PLATFORM: Option<&str> = Some("hyprland");

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const PLATFORM: Option<&str> = None;

fn main() -> ExitCode {
    logging::install();
    let overrides = configuration::from_environment();

    println!("srava {}", env!("CARGO_PKG_VERSION"));

    let (Some(platform), Some(settings_platform)) = (PLATFORM, srava_settings::Platform::current())
    else {
        // Refusing beats starting. A binary with no chord and no capture runs
        // happily and does nothing at all, which is the one failure a person
        // cannot tell apart from a broken keyboard.
        eprintln!(
            "srava has no platform crate for this target. The chord and the \
             capture are the two operations a platform must supply natively, \
             and there is nothing here to build them from."
        );
        return ExitCode::FAILURE;
    };

    println!("platform: {platform}");

    // Held until the process ends. A lock that cannot be taken for any
    // reason but another srava is logged and not fatal: refusing to start
    // over a cache directory would be worse than two instances.
    let _instance = match dirs::cache_dir().map(|dir| instance::one_instance(&dir.join("srava"))) {
        Some(Ok(lock)) => Some(lock),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
            tracing::info!("another srava is already running; this one exits");
            return ExitCode::SUCCESS;
        }
        Some(Err(e)) => {
            tracing::warn!(error = %e, "could not take the one-instance lock");
            None
        }
        None => {
            tracing::warn!("no cache directory; more than one srava can run");
            None
        }
    };

    // The surfaces own the main thread from here. Everything else is
    // constructed once the windows are real, which is the only moment they can
    // be driven at all.
    srava_surface::run(tauri::generate_context!(), move |surfaces| {
        if let Err(reason) = start(surfaces, settings_platform, overrides) {
            // Nothing has a surface to say this on yet: the failure is that
            // the system could not be assembled. Logged, because a process
            // opened from the Finder has nobody reading stderr, and ended,
            // because windows over nothing are the silent failure again.
            tracing::error!("srava could not start: {reason:#}");
            std::process::exit(1);
        }

        // The by-hand check, with everything else that needs a screen
        // (`launcher/docs/design.md` §1, Configuration): put the surfaces up with
        // something drawn in them, so a person can see whether the design is
        // what appears. After `start`, so it runs whether or not an agent was
        // reachable — what it checks is the surfaces, not the wiring.
        if std::env::var("SRAVA_SHOW").is_ok() {
            srava_surface::show_for_checking();
        }
    });

    ExitCode::SUCCESS
}

/// The folder a person chose: `SRAVA_CWD` as given, else the saved setting.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux")),
    expect(dead_code, reason = "only a platform with a crate starts an agent")
)]
fn chosen_folder<'a>(
    effective: &'a srava_settings::Effective,
    overrides: &'a srava_settings::Overrides,
) -> Option<&'a std::path::Path> {
    overrides.folder.as_deref().or_else(|| {
        effective
            .settings
            .folder
            .as_ref()
            .map(srava_settings::Folder::path)
    })
}

/// Everything that must live for the whole run, and the settings applied
/// now: every connection the components have is weak, so nothing else keeps
/// them alive once `start` returns (`apply::Held`).
#[cfg(any(target_os = "macos", target_os = "linux"))]
static HELD: std::sync::Mutex<Option<apply::Held>> = std::sync::Mutex::new(None);

/// What a platform supplies to `assemble`: the parts that are native to it.
///
/// Those are the whole of what a platform adds: the chord and the capture,
/// the sounds and the grants. The utterance is shared and so are the
/// surfaces.
#[cfg(any(target_os = "macos", target_os = "linux"))]
struct Native {
    sounds: Arc<dyn srava_prompt_builder::Sounds>,
    capture: Arc<dyn srava_prompt_builder::Capture>,
    grants: Arc<dyn srava_prompt_builder::Grants>,
    /// The pointer, when it is not the chord's own (Hyprland's is a poll of
    /// the compositor; macOS's helper reports both).
    pointer: Option<Arc<dyn srava_prompt_builder::Pointer>>,
    /// How this platform watches the first pair of chords.
    chords: apply::BuildChords,
    /// How it changes the keys watched, for each pair the person picks
    /// afterwards.
    rebind: apply::RebindChords,
}

/// Speech, on the microphone `microphone` records from.
///
/// The model loads on a thread of its own. This runs where the surfaces
/// are being assembled, before any window exists, and on a first run
/// `Whisper::load` downloads 141 MiB — done here, srava would show
/// nothing at all until that finished, which on a slow network cannot be
/// told apart from a hang. A chord pressed before the model is ready
/// reports `GaveUp`, which ends the gesture and takes the listening panel
/// down.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn hearing(microphone: Arc<srava_speech::Cpal>) -> Arc<dyn srava_prompt_builder::Speech> {
    Arc::new(srava_utterance::spoken::deferred::Deferred::loading(|| {
        match srava_speech::Whisper::load() {
            Ok(whisper) => Some(srava_utterance::spoken::Spoken::new(
                microphone,
                Arc::new(whisper),
            )),
            Err(why) => {
                // A GUI process has nobody reading stderr, so this is
                // logged rather than printed. The listening panel is what
                // tells a person, on the first gesture they try.
                tracing::error!(%why, "srava cannot hear");
                None
            }
        }
    }))
}

/// Constructs the settings, the parts the platform does not supply,
/// Prompt Builder on them all, and Agent Link's client; connects the
/// components through `srava_connect::Live`, and applies each setting a
/// person changes from then on.
///
/// Everything here is shared by both platforms, so that most of what
/// applies a setting is built and tested on either. Returns the sounds, so
/// the platform that has a sound of its own for an answer can silence it
/// with the rest.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn assemble(
    surfaces: srava_surface::Surfaces,
    platform: srava_settings::Platform,
    overrides: srava_settings::Overrides,
    native: Native,
) -> anyhow::Result<Arc<srava_connect::Mute>> {
    let path = dirs::config_dir().map(|dir| dir.join("srava").join("settings.toml"));
    let cpal = Arc::new(srava_speech::Cpal::new());
    // What changing the agent would end is the sessions the panel last
    // showed, so the panel is counted on its way to the screen.
    let counted = srava_connect::Counted::new(surfaces.sessions);
    let store = srava_settings::Store::new(
        platform,
        path,
        overrides.clone(),
        // Every edit is saved and applied on the `srava-settings` thread.
        edits::OnItsOwnThread::new(surfaces.settings),
        srava_settings::World {
            ends: {
                let counted = Arc::clone(&counted);
                Arc::new(move || counted.open())
            },
            microphones: Arc::new(|| {
                srava_speech::Cpal::devices()
                    .into_iter()
                    .map(|device| srava_settings::Microphone::Named {
                        id: device.id,
                        name: device.name,
                    })
                    .collect()
            }),
        },
    );
    let now = store.effective();
    cpal.choose(apply::microphone_id(&now.settings.microphone));

    // Each chord is told which source it opens: the source is fixed on the
    // down edge and never inferred from what arrives afterwards.
    let built = (native.chords)(&now.settings.chords)
        .map_err(anyhow::Error::msg)
        .context("the chords could not be watched")?;
    let pointer = built
        .pointer
        .clone()
        .or(native.pointer)
        .context("the platform supplies no pointer")?;
    let rechord = srava_connect::Rechord::new(built.chord);
    let repointer = srava_connect::Repointer::new(pointer);
    let sounds = srava_connect::Mute::new(native.sounds, now.settings.sounds);

    let speech = hearing(Arc::clone(&cpal));

    let builder = srava_prompt_builder::PromptBuilder::new(
        srava_prompt_builder::World {
            chord: Arc::clone(&rechord) as Arc<dyn srava_prompt_builder::Chord>,
            capture: native.capture,
            speech,
            pointer: Arc::clone(&repointer) as Arc<dyn srava_prompt_builder::Pointer>,
            clock: Arc::new(clock::Waiting::new()),
            grants: native.grants,
        },
        srava_prompt_builder::Person {
            listening: surfaces.listening,
            typing: surfaces.typing,
            chat: surfaces.chat,
            pointing: surfaces.pointing,
            permission: surfaces.permissions,
            sounds: Arc::clone(&sounds) as Arc<dyn srava_prompt_builder::Sounds>,
        },
    );

    // Where a new session works (`launcher/docs/design.md` §1).
    let started = std::env::current_dir().ok();
    let home = std::env::home_dir();
    let cwd = configuration::directory(
        chosen_folder(&now, &overrides),
        started.clone(),
        home.clone(),
    );
    // Session Manager and Turn View are built on each agent's link, and
    // every part connected, by `Live`: each prompt goes to Turn View in the
    // session current when it is handed on; with none, Session Manager is
    // asked to open one and the prompt goes to it.
    let live = Arc::new(srava_connect::Live::new(srava_connect::Template {
        directory: cwd,
        sessions: counted,
        cards: Arc::clone(&surfaces.turns) as Arc<dyn srava_turn_view::TurnScreen>,
        questions: surfaces.questions,
        prompts: builder,
    }));

    // The agent, on a thread of its own. Which agent is the effective
    // settings'. One that cannot be started is not fatal: the link reports
    // `Left`, so a prompt made then is shown failed
    // (`launcher/docs/design.md` §3, Life).
    let agents = agent::Agents::start(Arc::clone(&live), now.settings.agent.name())
        .context("the agent could not be started")?;

    // The saved value is the truth about starting at login: the system is
    // made to agree with it, once.
    apply::sync_login(&*surfaces.login, store.saved_login());

    let ports = apply::Ports {
        store: Arc::clone(&store),
        live,
        agents,
        rechord,
        repointer,
        sounds: Arc::clone(&sounds),
        cpal,
        login: surfaces.login,
        chords: native.rebind,
        overrides,
        started,
        home,
    };
    *HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(apply::Held {
        ports,
        applied: now.settings,
    });
    store.watch(Arc::new(|next| apply::apply(&HELD, &next)));
    Ok(sounds)
}

/// macOS's way to watch a pair of chords: a helper for each, which also
/// watches the pointer while one is held, so one `Chords` is both.
#[cfg(target_os = "macos")]
fn watch_chords(chords: &srava_settings::Chords) -> Result<apply::Built, String> {
    let speak = chords.speak().to_string();
    let write = chords.write().to_string();
    let watched = Arc::new(
        srava_macos::Chords::new(&[
            (speak.as_str(), srava_prompt_builder::Source::Spoken),
            (write.as_str(), srava_prompt_builder::Source::Written),
        ])
        .map_err(|why| why.to_string())?,
    );
    println!("listening for {speak} (Spoken) and {write} (Written)");
    Ok(apply::Built {
        chord: Arc::clone(&watched) as Arc<dyn srava_prompt_builder::Chord>,
        pointer: Some(watched as Arc<dyn srava_prompt_builder::Pointer>),
    })
}

/// macOS changes the chords by watching the new ones with new helpers.
#[cfg(target_os = "macos")]
fn rewatch_chords(chords: &srava_settings::Chords) -> Result<apply::Rebound, String> {
    watch_chords(chords).map(apply::Rebound::Replaced)
}

/// Constructs the platform's parts and hands them to `assemble`.
#[cfg(target_os = "macos")]
fn start(
    surfaces: srava_surface::Surfaces,
    platform: srava_settings::Platform,
    overrides: srava_settings::Overrides,
) -> anyhow::Result<()> {
    // The helper's path is baked in at build time as an absolute path into
    // `target/`, so a binary that was moved off its build machine — or one
    // whose `target/` was cleaned — has a chord and a capture that point at
    // nothing. Checked once, here, because the alternative is two
    // operations failing separately on every gesture with no shared cause
    // named anywhere.
    let helper = std::path::Path::new(srava_macos::HELPER_PATH);
    if !helper.exists() {
        anyhow::bail!(
            "the platform helper is missing from {}. It is built into \
             `target/` and referenced by absolute path, so this binary \
             cannot be moved off the machine that built it, and `cargo \
             clean` removes it. Rebuild with `cargo build`.",
            helper.display()
        );
    }

    let turns = Arc::clone(&surfaces.turns);
    // The platform's own sounds: the two a gesture makes, which Prompt
    // Builder plays, and a turn ending with an answer, which the answer card
    // sounds. Nothing waits on them and no rule is decided by them.
    let sounds = assemble(
        surfaces,
        platform,
        overrides,
        Native {
            sounds: Arc::new(srava_macos::MacosSound::new()),
            capture: Arc::new(srava_macos::MacosCapture::new()),
            grants: Arc::new(srava_macos::MacosGrants),
            pointer: None,
            chords: watch_chords,
            rebind: rewatch_chords,
        },
    )?;
    turns.sounds(Arc::new(chime::Muted::new(sounds)));
    Ok(())
}

/// Hyprland's own binds for a pair of chords, which it must hold before it
/// routes either chord's keys to the portal.
#[cfg(target_os = "linux")]
fn bind_keys(chords: &srava_settings::Chords) -> Result<(), String> {
    srava_hyprland::chord::register_binds(&chords.speak().to_string(), &chords.write().to_string())
        .map_err(|why| format!("hyprland's own global binds could not be registered: {why}"))
}

/// Hyprland's way to watch a pair of chords.
///
/// Hyprland only routes a physical key press into the portal's
/// `GlobalShortcuts` mechanism once these binds exist in its own keymap;
/// `Chord::start` only listens for what the portal reports, so without
/// registering them first, every other piece of the chord pipeline is
/// correct and pressing either chord's keys still does nothing at all.
/// Fallible, like macOS's `HELPER_PATH` check, so a failure ends start-up
/// loudly rather than producing a chord that can never fire, and is
/// reported to the page when it is a chord the person picked.
///
/// Nothing after that can fail, unlike macOS's `Chords::new`: the portal
/// session is only attempted once `start` is actually called by Prompt
/// Builder, and a failure there resolves to `Press::Lost` rather than
/// refusing to build at all.
#[cfg(target_os = "linux")]
fn register_chords(chords: &srava_settings::Chords) -> Result<apply::Built, String> {
    bind_keys(chords)?;
    Ok(apply::Built {
        chord: Arc::new(srava_hyprland::chord::HyprlandChord::new()),
        pointer: None,
    })
}

/// Hyprland changes the chords by rebinding the keys: the portal's shortcuts
/// do not depend on them, so the running chord and its portal session stay.
#[cfg(target_os = "linux")]
fn rebind_chords(chords: &srava_settings::Chords) -> Result<apply::Rebound, String> {
    bind_keys(chords)?;
    Ok(apply::Rebound::Kept)
}

/// Constructs the platform's parts and hands them to `assemble`.
///
/// Mirrors the macOS `start` above step for step, with Hyprland's adapters
/// in place of `AppKit`'s. Three differences, because `srava-hyprland` does
/// not build everything the macOS platform crate does:
///
/// - **No `HELPER_PATH` existence check.** macOS's chord and capture are a
///   helper binary baked into `target/` by absolute path; Hyprland's are
///   `hyprctl`/`grim`/`pw-play` subprocesses resolved on `$PATH` at the
///   time each one runs, so there is no absolute path to check up front —
///   a missing binary is `Unavailable`/logged where that call happens
///   (`srava_hyprland::capture`, `::sound`), not a start-up failure here.
/// - **The pointer is not the chord.** Unlike macOS's `Chords`, which is
///   one helper serving as both, Hyprland has two independent types for
///   the two roles (`srava_hyprland::chord`'s own doc: "Two ports, not one,
///   unlike macOS" — the portal's Activated/Deactivated carry no pointer,
///   so the chord queries `cursorpos` itself on a `Down`, and the pointer
///   polls the same call on a thread of its own while a gesture is drawn).
/// - **No chime.** `TurnCards.sounds` (the answer card's own sound) takes a
///   `SoundSurface`, which macOS has (`chime::Chime`, playing the system's
///   own `Glass`) and Hyprland does not. `SoundSurface`'s
///   own contract states this is a valid platform shape ("a platform with
///   no sounds implements this as nothing at all and breaks no rule"), so
///   `surfaces.turns.sounds` is simply never called here; an answer lands
///   silently on Linux until this platform has a sound of its own.
#[cfg(target_os = "linux")]
fn start(
    surfaces: srava_surface::Surfaces,
    platform: srava_settings::Platform,
    overrides: srava_settings::Overrides,
) -> anyhow::Result<()> {
    // Visibility only: `SRAVA_EXCLUDE_SELF` is read by
    // `srava_hyprland::capture::HyprlandCapture` itself, directly, at
    // capture time — nothing here reads or forwards its value
    // (`launcher/docs/conventions.md`, Writing: "nothing else reads the
    // environment" but the documented diagnostic exceptions). This line
    // only names the knob, so a support log shows it exists without this
    // crate taking a second reading of the same environment variable.
    tracing::info!(
        env = srava_hyprland::capture::EXCLUDE_SELF_ENV,
        "srava's own windows are excluded from a capture only when this is set"
    );

    // The platform's own sounds: the two a gesture makes, which Prompt
    // Builder plays. Nothing waits on them and no rule is decided by them.
    // (No answer-card chime on this platform — see this function's doc.)
    assemble(
        surfaces,
        platform,
        overrides,
        Native {
            sounds: Arc::new(srava_hyprland::sound::HyprlandSound::new()),
            capture: Arc::new(srava_hyprland::capture::HyprlandCapture::new(
                srava_surface::WINDOW_CLASS,
            )),
            grants: Arc::new(srava_hyprland::grants::HyprlandGrants),
            pointer: Some(Arc::new(srava_hyprland::chord::HyprlandPointer::new())),
            chords: register_chords,
            rebind: rebind_chords,
        },
    )?;

    println!("platform crate ready: srava-hyprland");
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn start(
    _surfaces: srava_surface::Surfaces,
    _platform: srava_settings::Platform,
    _overrides: srava_settings::Overrides,
) -> anyhow::Result<()> {
    anyhow::bail!("no platform crate supplies the chord and the capture here")
}

#[cfg(test)]
mod tests {
    /// Every file under `dir`, recursively: a scan that only opened the
    /// top would silently stop meaning what it says the day a module grew
    /// a submodule.
    fn source_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                source_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    /// Configuration is read once, by `configuration.rs`, and nothing else
    /// reads the environment but the diagnostics the conventions exempt
    /// (`launcher/docs/conventions.md`, Writing): the screen check and the
    /// log filter, each read where used; and the lock directory, the
    /// settings file's directory and the fallback working directory, OS
    /// paths read once at start and handed on as an argument, never read
    /// again.
    #[test]
    fn nothing_but_configuration_reads_the_environment() {
        // Spelt in pieces, so this test's own text is not what it finds.
        let reads = [
            ["env", "::var"].concat(),
            ["env", "::home_dir"].concat(),
            ["dir", "s::cache_dir"].concat(),
            ["dir", "s::config_dir"].concat(),
        ];
        let allowed = [
            format!("{}(\"SRAVA_SHOW\")", reads[0]),
            format!("{}()", reads[1]),
            format!("{}()", reads[2]),
            format!("{}()", reads[3]),
        ];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        source_files(&src, &mut files);
        for path in files {
            if path
                .file_name()
                .is_some_and(|name| name == "configuration.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file");
            for (n, line) in text.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                let reads_the_environment = reads.iter().any(|read| code.contains(read.as_str()));
                assert!(
                    !reads_the_environment || allowed.iter().any(|a| code.contains(a.as_str())),
                    "{}:{} reads the environment",
                    path.display(),
                    n + 1
                );
            }
        }
    }

    /// Linux's `start` registers Hyprland's binds: without them Hyprland
    /// routes no key press to the portal, and the chord never fires.
    /// `register_binds` talks to a live compositor, so this scans the
    /// code, comments left out, as `nothing_but_configuration_reads_the_environment`
    /// does.
    #[test]
    fn linux_start_registers_hyprlands_own_binds() {
        // Spelt in pieces, so this test's own text is not what it finds.
        let needle = ["srava_hyprland::chord::register_binds", "("].concat();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs");
        let text = std::fs::read_to_string(&path).expect("main.rs");
        let called = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .any(|line| line.contains(&needle));
        assert!(
            called,
            "Linux's start() must call register_binds, or Hyprland never \
             routes a key press into the portal and the chord never fires"
        );
    }
}
