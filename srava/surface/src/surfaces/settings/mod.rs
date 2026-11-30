//! Settings' `SettingsScreen`, against a real window.
//!
//! A renderer and nothing more. What a value means, and whether it is kept,
//! is Settings'; what lives here is the window, the folder picker Rust opens
//! for the page, and the operating system's login item.
//!
//! **A plain window, not a card.** Every other surface is a borderless
//! panel an event raises and a gesture puts away. This one is an ordinary
//! titled window a person opens from the menu bar, moves, and closes — and
//! closing hides it, as it does every window (nothing is ever closed).

pub(crate) mod contract;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use srava_settings::{Edit, Emit, LoginItem, Platform, Refusal, SettingsScreen, Value};
use tauri::Manager as _;
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt as _;

use self::contract::{SettingsField, SettingsOutcome, SettingsPage, SettingsTold, SettingsValue};
use crate::bridge::page::Page;
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// What the settings window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Settings.label(),
    page: "settings.html",
    title: "srava — settings",
};

/// The window's size, in logical pixels.
pub(crate) const SETTINGS_SIZE: (f64, f64) = (560.0, 640.0);

/// The window, and the close button that only puts it away.
pub(crate) fn wire(surface: Arc<Surface>) -> Arc<SettingsPresent> {
    let window = surface.window().clone();
    let away = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Err(e) = away.hide() {
                tracing::warn!(error = %e, "the settings window could not be put away");
            }
        }
    });
    Arc::new(SettingsPresent::new(surface))
}

/// Draws the settings page.
pub(crate) struct SettingsPresent {
    surface: Arc<Surface>,
    /// The page, told only what the settings page can be told.
    page: Page<SettingsTold>,
    /// The latest page shown, so an edit that never reaches Settings can be
    /// answered on it.
    latest: Mutex<Option<SettingsPage>>,
    /// Where an edit goes, once Settings has started the screen.
    emit: Mutex<Option<Emit<Edit>>>,
    /// The page's `receive` exists.
    loaded: AtomicBool,
}

/// The type and nothing else: the page holds folders and device names.
impl fmt::Debug for SettingsPresent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsPresent").finish_non_exhaustive()
    }
}

impl SettingsPresent {
    pub(crate) fn new(surface: Arc<Surface>) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            latest: Mutex::new(None),
            emit: Mutex::new(None),
            loaded: AtomicBool::new(false),
        }
    }

    /// The menu bar's `Settings…`: a fresh page (the microphones present
    /// now), and the window in front.
    pub(crate) fn open(&self) {
        self.hand_over(Edit::Open);
        let window = self.surface.window();
        if let Err(e) = window.show().and_then(|()| window.set_focus()) {
            tracing::warn!(error = %e, "the settings window could not be shown");
        }
        // Hyprland's window rule maps it parked, like every srava window.
        #[cfg(target_os = "linux")]
        self.surface.centre_on_hyprland(SETTINGS_SIZE);
    }

    /// The page loaded: what was sent before it reached nothing, and Settings
    /// is asked for a page to draw.
    pub(crate) fn ready(&self) {
        self.page.resend();
        self.loaded.store(true, Ordering::SeqCst);
        self.hand_over(Edit::Open);
    }

    /// The page set a value, or confirmed one.
    pub(crate) fn edited(&self, value: SettingsValue, confirmed: bool) {
        match value.into_value(Platform::current()) {
            Ok(value) => self.hand_over(if confirmed {
                Edit::Confirm(value)
            } else {
                Edit::Set(value)
            }),
            Err((field, refusal)) => self.refuse(field, &refusal),
        }
    }

    /// Opens the folder picker over the settings window; the folder chosen is
    /// set like any other value.
    pub(crate) fn pick_folder(self: &Arc<Self>) {
        let this = Arc::clone(self);
        self.surface
            .window()
            .app_handle()
            .dialog()
            .file()
            .set_parent(self.surface.window())
            .pick_folder(move |chosen| {
                // None: the picker was dismissed.
                let Some(chosen) = chosen else {
                    return;
                };
                let folder = chosen
                    .into_path()
                    .map_err(|_| Refusal::RelativeFolder)
                    .and_then(srava_settings::Folder::new);
                match folder {
                    Ok(folder) => this.hand_over(Edit::Set(Value::Folder(Some(folder)))),
                    Err(refusal) => this.refuse(SettingsField::Folder, &refusal),
                }
            });
    }

    /// Puts the window away.
    pub(crate) fn close(&self) {
        if let Err(e) = self.surface.window().hide() {
            tracing::warn!(error = %e, "the settings window could not be put away");
        }
    }

    /// Answers on the latest page: the edit was refused before Settings.
    fn refuse(&self, field: SettingsField, refusal: &Refusal) {
        let Some(latest) = self
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            tracing::warn!("an edit was refused before any page was shown");
            return;
        };
        self.page.send(SettingsTold::Page(
            latest.with_outcome(SettingsOutcome::refused(field, refusal)),
        ));
    }

    /// Hands `edit` to Settings, when it has started the screen.
    fn hand_over(&self, edit: Edit) {
        let started = self
            .emit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(to_settings) = started {
            to_settings(edit);
        }
    }
}

/// Settings' `SettingsScreen`.
impl SettingsScreen for SettingsPresent {
    fn start(&self, emit: Emit<Edit>) {
        *self.emit.lock().unwrap_or_else(PoisonError::into_inner) = Some(emit);
        // A page that loaded first asked for its page to no one.
        if self.loaded.load(Ordering::SeqCst) {
            self.hand_over(Edit::Open);
        }
    }

    fn show(&self, page: srava_settings::Page) {
        let page = SettingsPage::of(&page);
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(page.clone());
        self.page.send(SettingsTold::Page(page));
    }
}

/// Launch at login, through the operating system's login items.
pub(crate) struct Autostart(pub(crate) tauri::AppHandle<tauri::Wry>);

impl LoginItem for Autostart {
    fn set(&self, on: bool) -> Result<(), String> {
        let login = self.0.autolaunch();
        if on { login.enable() } else { login.disable() }.map_err(|e| e.to_string())
    }

    fn enabled(&self) -> Result<bool, String> {
        self.0.autolaunch().is_enabled().map_err(|e| e.to_string())
    }
}
