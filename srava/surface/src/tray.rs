//! The menu bar item, which is the one place a person reaches srava
//! unprompted.
//!
//! Every other surface is raised by something happening — a chord held, an
//! agent asking, a turn finishing. Choosing a session is not: it is a person
//! deciding something about srava when nothing is going on, and there is
//! nowhere else for that to start. srava has no Dock icon and no window of
//! its own until a gesture puts one up, so the menu bar is it.
//!
//! A menu rather than a chord: a third global shortcut would be
//! hardcoded beside the other two, and making it configurable needs
//! somewhere to keep configuration that does not exist.
//!
//! Nothing here decides anything. An item is pressed and the surface it
//! names is asked to open itself.

use std::sync::Arc;

use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::TrayIconBuilder;

use crate::surfaces::sessions::SessionsPresent;
use crate::surfaces::settings::SettingsPresent;

/// The tray's items (`surface/docs/design.md` §1): nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tray {
    /// Shows Session Manager's window, or hides it if shown.
    Sessions,
    /// Shows Settings' window.
    Settings,
    /// Ends srava. The menu bar is the only way out of a process with no
    /// Dock icon and no window of its own.
    Quit,
}

impl Tray {
    const ALL: [Self; 3] = [Self::Sessions, Self::Settings, Self::Quit];

    const fn id(self) -> &'static str {
        match self {
            Self::Sessions => "sessions",
            Self::Settings => "settings",
            Self::Quit => "quit",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Sessions => "Sessions…",
            Self::Settings => "Settings…",
            Self::Quit => "Quit srava",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.id() == id)
    }
}

/// Puts srava in the menu bar.
///
/// # Errors
///
/// If the menu or the tray icon cannot be built.
pub(crate) fn install(
    app: &tauri::AppHandle<tauri::Wry>,
    sessions: Arc<SessionsPresent>,
    settings: Arc<SettingsPresent>,
) -> tauri::Result<()> {
    let items =
        Tray::ALL.map(|item| MenuItem::with_id(app, item.id(), item.label(), true, None::<&str>));
    let items = items.into_iter().collect::<tauri::Result<Vec<_>>>()?;
    let items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items
        .iter()
        .map(|item| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let menu = Menu::with_items(app, &items)?;

    let mut tray = TrayIconBuilder::with_id("srava");
    // An icon is what makes the item visible, but a menu bar item without
    // one is still a menu bar item — and refusing to start over it would
    // take the chord and the capture down with it. Logged, not fatal.
    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    } else {
        tracing::warn!("srava has no window icon for the menu bar; the item will be unlabelled");
    }

    tray
        // A template image on macOS: the menu bar inverts it with the rest
        // of the bar, so one icon serves light and dark.
        .icon_as_template(true)
        .menu(&menu)
        // The menu is the whole of it: a left click opens the same menu
        // rather than doing something a person did not choose from a list.
        .show_menu_on_left_click(true)
        .on_menu_event(
            move |app, event: MenuEvent| match Tray::from_id(event.id().as_ref()) {
                // Shown or hidden; the sessions screen asks for the list each
                // time it is shown, not the tray.
                Some(Tray::Sessions) => sessions.toggle(),
                // Opened, not toggled: a window with a title bar has its own
                // close button.
                Some(Tray::Settings) => settings.open(),
                Some(Tray::Quit) => app.exit(0),
                None => tracing::warn!(
                    item = event.id().as_ref(),
                    "a menu item nothing answers was pressed"
                ),
            },
        )
        .build(app)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Tray;

    #[test]
    fn the_tray_holds_sessions_settings_and_quit_and_nothing_else() {
        assert_eq!(Tray::ALL, [Tray::Sessions, Tray::Settings, Tray::Quit]);
        for item in Tray::ALL {
            assert_eq!(Tray::from_id(item.id()), Some(item));
        }
        assert_eq!(Tray::from_id("preferences"), None);
    }
}
