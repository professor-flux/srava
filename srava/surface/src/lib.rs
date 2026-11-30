//! The host: the event loop, and the windows the surfaces are drawn in.
//!
//! [`screens`] holds what the surfaces mean and the rest of this crate holds
//! where they are. The split is what lets every rule in `screens` be tested
//! with no screen present, and it is why nothing outside it decides anything:
//! this file builds the windows, applies their platform properties, and
//! carries messages between the webviews and the ports.
//!
//! Six windows (`surface/docs/design.md` §1):
//!
//! ```text
//!   overlay    full-screen, click-through, the watched trail.
//!   listening  beside the pointer while the chord is held: the words as
//!              they are heard, and the room as a waveform.
//!   consent    hanging from the top of the pointer's screen: a question
//!              the agent asked, or a grant srava is missing,
//!              answered with a click or Escape.
//!   answer     hanging from the same place: what the agent said, under
//!              what was asked, and the field a written gesture opens.
//!   sessions   hanging from the same place, opened from the menu bar: the
//!              agent's sessions, one to choose.
//!   settings   an ordinary titled window, opened from the menu bar: what
//!              a person chooses about srava.
//! ```
//!
//! All are built hidden at boot and never closed. A window costs 103–272 ms
//! to build and microseconds to show, and the overlay must appear inside the
//! span of a keypress — so the cost is paid where nothing is waiting.

// Not `forbid`: giving a Tauri window its platform behaviour takes `unsafe`,
// which is what a native binding is and what the platform crates are
// excepted for in the same way (`surface/docs/conventions.md`, The windows). Four
// blocks, each with its own `#[expect]` naming what it does: the cast that
// reaches the `NSWindow` behind a Tauri window, in `Surface::on_ns_window`;
// and in `appkit`, the only thing that cast hands the window to, the
// reclassification into an `NSPanel`, the `canBecomeKeyWindow` override, and
// reading the class back. On Linux one more, in `run`: the environment
// variable that turns WebKitGTK's DMA-BUF renderer off.
#![deny(unsafe_code)]

mod bridge;
mod contract;
// The protocol values Surface's tests build: one file, which its
// integration tests include too.
#[cfg(test)]
#[path = "../tests/support/fixtures.rs"]
mod fixtures;
mod platform;
pub mod screens;
mod surfaces;
pub mod table;
mod tokens;
mod tray;
mod window;

use std::sync::{Arc, Mutex, PoisonError};

use screens::consent::questions::ConsentAsk;
use srava_session_manager::SessionsScreen;
use srava_settings::{LoginItem, SettingsScreen};
use tauri::Manager as _;

pub use contract::export_bindings;
pub use screens::answer::turns::TurnCards;
pub use surfaces::overlay::OverlayCanvas;
pub use tokens::{export_tokens, shared_token_names};

/// The class Hyprland reports for every one of srava's windows
/// (`hyprctl clients -j`'s `class`), confirmed live. Its window rule is
/// matched on it; a capture that leaves srava's own windows out is given
/// it.
#[cfg(target_os = "linux")]
pub const WINDOW_CLASS: &str = "srava";

use crate::bridge::newest::Newest;
use crate::surfaces::answer::{self, AnswerPresent};
use crate::surfaces::consent::{self, ConsentPresent};
use crate::surfaces::listening::{self, ListeningPresent};
use crate::surfaces::overlay as canvas;
use crate::surfaces::sessions;
use crate::surfaces::settings;
use crate::window::spec::Spec;
use crate::window::surface;

#[cfg(target_os = "macos")]
use crate::platform::appkit;

/// The screens the surfaces supply, ready to hand to the components that
/// meet a person through them.
///
/// They are separate values because they are separate operations, and none
/// of their users can tell which of them share a window. Co-location is not
/// knowledge.
pub struct Surfaces {
    /// Session Manager's screen: the sessions panel.
    pub sessions: Arc<dyn SessionsScreen>,
    /// Turn View's `TurnScreen`: the answer card. Concrete, so the wiring
    /// can hand it the sound a finished turn makes.
    pub turns: Arc<TurnCards>,
    /// Turn View's `QuestionScreen`: the consent card.
    pub questions: Arc<dyn srava_turn_view::QuestionScreen>,
    /// Prompt Builder's other four screens (`prompt-builder/docs/design.md` §1): the
    /// listening panel, the field in the answer card, the sheet drawn on, and
    /// the grant cards in the consent card's stack.
    pub listening: Arc<dyn srava_prompt_builder::ListeningScreen>,
    pub typing: Arc<dyn srava_prompt_builder::TypingScreen>,
    /// Prompt Builder's `ChatScreen`: where a person writes in the
    /// conversation beside the sessions list.
    pub chat: Arc<dyn srava_prompt_builder::ChatScreen>,
    pub pointing: Arc<dyn srava_prompt_builder::PointingScreen>,
    pub permissions: Arc<dyn srava_prompt_builder::PermissionScreen>,
    /// Settings' screen: the settings window.
    pub settings: Arc<dyn SettingsScreen>,
    /// Whether srava starts at login, through the operating system.
    pub login: Arc<dyn LoginItem>,
}

impl core::fmt::Debug for Surfaces {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Surfaces")
    }
}

/// Shows the surfaces with something drawn in them, for the by-hand check.
///
/// On the by-hand list with everything else that needs a screen: nothing here
/// can assert, because what it checks is whether a person sees the surfaces.
/// Driven by `SRAVA_SHOW` so it cannot happen by accident.
pub fn show_for_checking() {
    if let Some(shown) = CHECKING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        shown();
    }
}

/// Set once, by `run`, so `show_for_checking` has something to call.
static CHECKING: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

/// Whether a URL is one of the app's own pages, as Tauri serves them: the
/// `tauri` scheme on macOS, or `http`/`https` on `tauri.localhost` at no
/// explicit port — Tauri never serves its own pages on a nonstandard one —
/// where the custom scheme is carried over HTTP instead (Windows, Android —
/// `https` only with `useHttpsScheme`) — and, only in a build not made by the
/// Tauri CLI (`tauri dev`, or plain `cargo build`), the dev server's origin,
/// where the pages are served from then.
fn is_own_page(url: &tauri::Url, dev: Option<&tauri::Url>) -> bool {
    url.scheme() == "tauri"
        || (matches!(url.scheme(), "http" | "https")
            && url.host_str() == Some("tauri.localhost")
            && url.port().is_none())
        || dev.is_some_and(|dev| url.origin() == dev.origin())
}

/// Marks a page as drawn on Linux (`<html data-host="linux">`), where no
/// material stands behind it. Run at document start, when the root element
/// may not exist yet, so it waits for it rather than assuming it.
#[cfg(target_os = "linux")]
const LINUX_PAGE: &str = r#"(() => {
  const mark = () => { document.documentElement.dataset.host = "linux"; };
  if (document.documentElement) { mark(); return; }
  new MutationObserver((_, watching) => {
    if (document.documentElement) { mark(); watching.disconnect(); }
  }).observe(document, { childList: true });
})();"#;

/// Whether a panel or card can be resized — by srava, which sizes each one
/// to what it draws, never by a person. Off Linux, not at all. On Linux it
/// must be: GTK holds a window that is not resizable at its page's natural
/// size, `WebKitGTK`'s 200×200, and ignores every size asked of it —
/// confirmed live: the listening panel stayed 200×200 with its words cut
/// off. The size itself is Hyprland's to set
/// (`platform::hyprland::set_frame`).
const RESIZABLE: bool = cfg!(target_os = "linux");

/// The windows, built.
struct Windows {
    overlay: surface::Surface,
    listening: surface::Surface,
    consent: surface::Surface,
    answer: surface::Surface,
    sessions: surface::Surface,
    settings: surface::Surface,
}

/// Builds every window, hidden, and puts the overlay where it belongs.
///
/// Separated from `run` because it is the part with no decisions in it:
/// builders, the overlay's extent, and the platform properties.
/// Everything that follows in `run` is wiring.
fn windows(handle: &tauri::AppHandle<tauri::Wry>) -> tauri::Result<Windows> {
    // The dev server is trusted only when the pages actually come from it:
    // a build with the CLI's custom protocol embeds them and names none.
    let dev = tauri::is_dev()
        .then(|| handle.config().build.dev_url.clone())
        .flatten();

    let builder = |spec: Spec| {
        let window = tauri::WebviewWindowBuilder::new(
            handle,
            spec.label,
            tauri::WebviewUrl::App(spec.page.into()),
        )
        .title(spec.title)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        // A surface only ever shows its own page. Nothing it draws is a link
        // (agent links stay inert), so a navigation is a bug or an attack, and either way it
        // does not leave the app's own files.
        .on_navigation({
            let dev = dev.clone();
            move |url| is_own_page(url, dev.as_ref())
        });
        // No material is put behind the page off macOS, so the page paints
        // its own ground (`app/src/design/surface.css`), told which host it
        // is on before its first paint.
        #[cfg(target_os = "linux")]
        let window = window.initialization_script(LINUX_PAGE);
        window
    };

    // All hidden, all undecorated, all transparent. Nothing is shown until
    // something has been drawn into it.
    let overlay = surface::Surface::new(
        builder(canvas::SPEC)
            // Never `fullscreen(true)`: native fullscreen moves a window
            // into a space of its own and takes over its level, which
            // undoes the one property the overlay exists for — it must
            // cover what is in front, not become a space beside it.
            // Measured: with `fullscreen(true)` the window comes back at
            // level 0 however it is set.
            //
            // Nor `maximized(true)`, which stops at the visible frame and
            // leaves the menu bar and the Dock uncovered — 1470x830 of a
            // 1470x956 screen, measured. The overlay is the screen, so it
            // is placed over the whole of it below.
            .build()?,
    );

    // The listening panel is sized and placed by its own rule on every
    // appearance (`screens::listening::extent`, `place::hud`); this is only the
    // size it waits at.
    let (width, height) = screens::listening::extent(0.0);
    let listening = surface::Surface::new(
        builder(listening::SPEC)
            .inner_size(width, height)
            .resizable(RESIZABLE)
            .shadow(false)
            .build()?,
    );

    // Sized and placed by its own rule on every appearance (`card_size`,
    // `place::card`); this is only the size it waits at.
    let consent = surface::Surface::new(
        builder(consent::SPEC)
            .inner_size(consent::CONSENT_WIDTH, window::size::CARD_FLOOR_HEIGHT)
            .resizable(RESIZABLE)
            .shadow(false)
            .build()?,
    );

    // Sized and placed by the same rule as the consent card.
    let answer = surface::Surface::new(
        builder(answer::SPEC)
            .inner_size(
                answer::ANSWER_WIDTH + 2.0 * window::size::SHADOW_SIDE,
                window::size::CARD_FLOOR_HEIGHT,
            )
            .resizable(RESIZABLE)
            .shadow(false)
            .build()?,
    );

    // And so is the sessions panel: a card a person opens, not one an event
    // raises.
    let sessions = surface::Surface::new(
        builder(sessions::SPEC)
            .inner_size(
                sessions::OPEN_WIDTH + 2.0 * window::size::SHADOW_SIDE,
                window::size::CARD_FLOOR_HEIGHT,
            )
            .resizable(RESIZABLE)
            .shadow(false)
            .build()?,
    );

    // The settings window is the one ordinary window: titled, movable,
    // opaque, and neither above the others nor kept out of the taskbar. It
    // is never closed either (`surfaces::settings::wire`).
    let settings = surface::Surface::new(
        tauri::WebviewWindowBuilder::new(
            handle,
            settings::SPEC.label,
            tauri::WebviewUrl::App(settings::SPEC.page.into()),
        )
        .title(settings::SPEC.title)
        .inner_size(settings::SETTINGS_SIZE.0, settings::SETTINGS_SIZE.1)
        .visible(false)
        .on_navigation({
            let dev = dev.clone();
            move |url| is_own_page(url, dev.as_ref())
        })
        .build()?,
    );

    // The event loop is running by the time `setup` is called, but a
    // window built inside it is not yet realised. `realise` and `cover`
    // go to the main thread, which is where AppKit will accept these.
    #[cfg(target_os = "macos")]
    {
        overlay.realise(appkit::Kind::Overlay);
        listening.realise(appkit::Kind::Listening);
        consent.realise(appkit::Kind::Consent);
        answer.realise(appkit::Kind::Answer);
        sessions.realise(appkit::Kind::Sessions);

        // The overlay covers its screen entirely, menu bar and Dock
        // included, because a mark is drawn on what was captured and the
        // capture is the whole display. The screen is the pointer's.
        overlay.cover();
    }

    // The overlay and the listening panel let every click pass through them
    // to whatever is behind (`surface/docs/design.md` §3); the other three
    // take the pointer themselves — the split macOS decides inside
    // `realise`, per-`Kind` (`appkit::Kind::ignores_mouse`).
    // Set here, before either is ever shown: `Surface::click_through`
    // defers the actual GTK call to the window's own `realize` signal, so
    // this does not need to wait for the window to be real first.
    //
    // srava's window rule goes first, before any window has mapped: it is
    // matched by class when a window maps, never applied after.
    #[cfg(target_os = "linux")]
    {
        platform::hyprland::apply(WINDOW_CLASS);
        overlay.click_through(true);
        listening.click_through(true);
    }

    Ok(Windows {
        overlay,
        listening,
        consent,
        answer,
        sessions,
        settings,
    })
}

/// srava lives in the menu bar, not the Dock.
///
/// Without this it is an ordinary application: a Dock tile, a name in the
/// app switcher, and — because a regular application activates when one of
/// its windows takes key — a panel that pulls focus off whatever a person
/// was working in, which is the very window they are choosing a session
/// *about*.
///
/// Set here rather than in `Info.plist` because `tauri dev` runs the binary
/// with no bundle to read one from, and a fix a person cannot see in the
/// build they are running is not a fix.
fn keep_out_of_the_dock(app: &mut tauri::App<tauri::Wry>) {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Builds every window, hidden, and hands back the ports.
///
/// The callback runs once the event loop is up and the windows are real —
/// which is the only moment their properties may be applied, and the
/// only moment the runtime may be started with ports that will actually draw.
///
/// This does not return: Tauri owns the main thread from here, because `AppKit`
/// owns it and admits no other. Called from `main` before any other thread
/// starts: on Linux it sets an environment variable first.
///
/// `context` is `tauri::generate_context!()`, expanded in the binary, whose
/// crate holds `tauri.conf.json`.
///
/// # Panics
///
/// If Tauri cannot build a window or start its event loop. There is no surface
/// to report that failure on, which is the one thing this function exists to
/// provide.
#[expect(
    clippy::too_many_lines,
    reason = "wires every surface, its window, and what they share with the others, in one place \
              (surface/docs/design.md §1, run); splitting it would scatter the wiring rather than shorten it"
)]
pub fn run(context: tauri::Context<tauri::Wry>, ready: impl FnOnce(Surfaces) + Send + 'static) {
    // WebKitGTK's DMA-BUF renderer draws nothing on some drivers; turning
    // it off is WebKitGTK's own workaround, read once when the first
    // webview is made.
    #[cfg(target_os = "linux")]
    #[expect(
        unsafe_code,
        reason = "changing the environment is unsafe while another thread may read it"
    )]
    // SAFETY: `run` is called before any other thread starts (its doc), and
    // before any webview that reads the variable exists.
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    // Every command a page may call, one per surface. There is no
    // `mount_events`: nothing is an event (`bridge::page`).
    let specta = contract::builder();
    tauri::Builder::default()
        // Both are driven from Rust and never from a page: no capability
        // grants either (`surface/docs/design.md` §2).
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            // Built without the CLI, the pages come from `devUrl`, and Tauri
            // gives that origin every window's grant. A debug build may;
            // a release build would hand the consent card to whatever holds
            // the port under a name that sounds shippable.
            if tauri::is_dev() && !cfg!(debug_assertions) {
                return Err("a release build made without the Tauri CLI has no \
                            pages of its own; build it with `tauri build`"
                    .into());
            }

            keep_out_of_the_dock(app);

            let handle = app.handle().clone();

            let Windows {
                overlay,
                listening: listening_window,
                consent: consent_window,
                answer: answer_window,
                sessions: sessions_window,
                settings: settings_window,
            } = windows(&handle)?;

            let overlay = Arc::new(overlay);
            let listening_window = Arc::new(listening_window);
            let consent_window = Arc::new(consent_window);
            let answer_window = Arc::new(answer_window);
            let sessions_window = Arc::new(sessions_window);

            let canvas = Arc::new(OverlayCanvas::new(Arc::clone(&overlay)));
            let listening = Arc::new(ListeningPresent::new(Arc::clone(&listening_window)));

            // What the consent card, the answer card and the sessions window
            // share.
            let cards = Arc::new(screens::keyboard::Cards::default());
            // What a person calls each session: learnt from the turns the
            // answer card is shown, read when the consent card asks.
            let names = Arc::new(screens::names::SessionNames::default());
            let consent = Arc::new(ConsentPresent::new(
                Arc::clone(&consent_window),
                Arc::clone(&answer_window),
                Arc::clone(&sessions_window),
                Arc::clone(&cards),
                Arc::clone(&names),
            ));
            let answer = Arc::new(AnswerPresent::new(
                Arc::clone(&answer_window),
                Arc::clone(&consent_window),
                Arc::clone(&sessions_window),
                Arc::clone(&cards),
            ));
            answer::watch_the_pointer(Arc::clone(&answer_window));
            let ask = Arc::new(ConsentAsk::new(Arc::clone(&consent)));
            // Turn View's two screens: the answer card, told what changed in
            // the turns, and the consent card, asked each question.
            let turns = Arc::new(TurnCards::new(
                Arc::clone(&answer) as Arc<dyn screens::answer::Present>,
                names,
            ));
            // Session Manager's screen, and Settings' window: the two the menu
            // bar item opens.
            let sessions_present = sessions::wire(
                Arc::clone(&sessions_window),
                Arc::clone(&cards),
                Arc::clone(&answer_window),
                Arc::clone(&consent_window),
            );
            let settings_present = settings::wire(Arc::new(settings_window));
            tray::install(
                &handle,
                Arc::clone(&sessions_present),
                Arc::clone(&settings_present),
            )?;
            // The conversation beside the sessions list draws every turn of
            // its session, so it is shown each list the answer card is:
            // read there, never answered. The table says so, and this
            // wiring does not compile if it stops saying so.
            const {
                assert!(matches!(
                    table::read_beside(table::Screen::Turns),
                    Some(table::Window::Sessions)
                ));
            };
            turns.also(Arc::clone(&sessions_present) as Arc<dyn srava_turn_view::TurnScreen>);
            // …and decides where a new reply is read: in the conversation
            // open on its session, or on the answer card once the panel has
            // made way.
            turns.conversing(
                Arc::clone(&sessions_present) as Arc<dyn screens::answer::turns::Conversing>
            );
            let field = Arc::new(answer::typing::TypingField::new(Arc::clone(&answer)));
            let permissions = Arc::new(consent::PermissionCards::new(Arc::clone(&consent)));

            answer::watch_clicks_outside(&answer_window, &answer, &field);

            // The app holds them for the life of the process, so a caller that
            // drops what `ready` was given does not take the windows'
            // renderers with it. Each surface's command reaches its own
            // through them, and no other's. What a message means is decided
            // by the port it reaches, never here.
            app.manage(listening::contract::Wired {
                present: Arc::clone(&listening),
                newest: Mutex::new(Newest::default()),
            });
            app.manage(consent::contract::Wired {
                present: Arc::clone(&consent),
                ask: Arc::clone(&ask),
                newest: Mutex::new(Newest::default()),
            });
            app.manage(answer::contract::Wired {
                present: Arc::clone(&answer),
                typing: Arc::clone(&field),
                turns: Arc::clone(&turns),
                newest: Mutex::new(Newest::default()),
            });
            app.manage(sessions::contract::Wired {
                present: Arc::clone(&sessions_present),
                newest: Mutex::new(Newest::default()),
            });
            app.manage(settings::contract::Wired {
                present: Arc::clone(&settings_present),
                newest: Mutex::new(Newest::default()),
            });
            app.manage(canvas::contract::Wired {
                canvas: Arc::clone(&canvas),
                newest: Mutex::new(Newest::default()),
            });

            {
                let answer = Arc::clone(&answer);
                let listening = Arc::clone(&listening);
                let permissions = Arc::clone(&permissions);
                *CHECKING.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(Box::new(move || {
                        use screens::answer::{Present as _, Told};
                        use srava_prompt_builder::{ListeningScreen as _, PermissionScreen as _};

                        answer.show(&Told::AgentGone);
                        permissions.show(vec![srava_prompt_builder::Permission::Capture]);
                        // The overlay is deliberately not shown. It shows
                        // nothing and takes no click, so there is nothing in
                        // it a person could check. In production it only
                        // ever appears over the screen a drawing is on.
                        // The listening panel is shown as a gesture would
                        // show it, hearing something.
                        listening.show(srava_prompt_builder::Listening::Open {
                            words: Some(srava_prompt_builder::Text::new("what is on this screen")),
                            level: srava_prompt_builder::Loudness::new(0.3),
                            near: srava_prompt_builder::Point::new(0, 0),
                        });
                    }));
            }

            ready(Surfaces {
                listening: Arc::clone(&listening) as Arc<dyn srava_prompt_builder::ListeningScreen>,
                typing: field,
                chat: Arc::clone(&sessions_present) as Arc<dyn srava_prompt_builder::ChatScreen>,
                pointing: Arc::clone(&canvas) as Arc<dyn srava_prompt_builder::PointingScreen>,
                permissions,
                settings: settings_present,
                login: Arc::new(settings::Autostart(handle.clone())),
                sessions: sessions_present,
                turns,
                questions: Arc::clone(&ask) as Arc<dyn srava_turn_view::QuestionScreen>,
            });

            Ok(())
        })
        .run(context)
        .expect("the event loop");
}

#[cfg(test)]
mod tests {
    use super::is_own_page;

    /// A surface may be navigated only among the app's own pages — and, in a
    /// build not made by the Tauri CLI, the dev server's, which is where the
    /// pages are then.
    #[test]
    fn only_the_apps_own_pages_can_be_navigated_to() {
        let url = |text: &str| tauri::Url::parse(text).expect("a URL");
        assert!(is_own_page(&url("tauri://localhost/answer.html"), None));
        assert!(is_own_page(
            &url("http://tauri.localhost/answer.html"),
            None
        ));
        assert!(!is_own_page(&url("https://example.com/"), None));
        assert!(!is_own_page(
            &url("http://tauri.localhost.example.com/"),
            None
        ));
        assert!(!is_own_page(&url("file:///etc/passwd"), None));

        // Built without the CLI's custom protocol there is no dev server to
        // trust, and a page on localhost is anyone's.
        assert!(!is_own_page(
            &url("http://localhost:5173/answer.html"),
            None
        ));
        let dev = url("http://localhost:5173");
        assert!(is_own_page(
            &url("http://localhost:5173/answer.html"),
            Some(&dev)
        ));
        assert!(!is_own_page(
            &url("http://localhost:5174/answer.html"),
            Some(&dev)
        ));
        assert!(!is_own_page(
            &url("https://localhost:5173/answer.html"),
            Some(&dev)
        ));

        // `tauri.localhost` is the host of the app's own pages only under
        // `http` or `https` (Windows and Android, depending on
        // `useHttpsScheme`) — never under a scheme no Tauri build serves it
        // on, host match or not.
        assert!(is_own_page(
            &url("https://tauri.localhost/answer.html"),
            None
        ));
        for other in [
            "ftp://tauri.localhost/answer.html",
            "ws://tauri.localhost/",
            "file://tauri.localhost/etc/passwd",
            "data://tauri.localhost/",
        ] {
            assert!(!is_own_page(&url(other), None), "{other}");
        }

        // Tauri never serves its own pages on a nonstandard port, so a port
        // on `tauri.localhost` is not the app's, host match or not.
        assert!(!is_own_page(
            &url("http://tauri.localhost:8080/answer.html"),
            None
        ));
    }
}
