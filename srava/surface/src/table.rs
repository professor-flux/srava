//! The window table (`surface/docs/design.md` §3): which
//! window shows each screen port a component owns. A total function with no
//! wildcard, so a screen is in exactly one window by construction, and a new
//! screen does not compile until it has one (§2, Each screen shown once).

/// The windows srava builds, each known only by its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Sessions,
    Answer,
    Consent,
    Listening,
    Overlay,
    Settings,
}

impl Window {
    pub const ALL: [Self; 6] = [
        Self::Sessions,
        Self::Answer,
        Self::Consent,
        Self::Listening,
        Self::Overlay,
        Self::Settings,
    ];

    /// The webview's label: how a message is attributed to its window, and
    /// the only name a capability grants by.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sessions => "sessions",
            Self::Answer => "answer",
            Self::Consent => "consent",
            Self::Listening => "listening",
            Self::Overlay => "overlay",
            Self::Settings => "settings",
        }
    }
}

/// Every screen port a component owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Session Manager's `SessionsScreen`.
    Sessions,
    /// Turn View's `TurnScreen`.
    Turns,
    /// Turn View's `QuestionScreen`.
    Questions,
    /// Prompt Builder's `TypingScreen`.
    Typing,
    /// Prompt Builder's `ChatScreen`.
    Chat,
    /// Prompt Builder's `PermissionScreen`.
    Permission,
    /// Prompt Builder's `ListeningScreen`.
    Listening,
    /// Prompt Builder's `PointingScreen`.
    Pointing,
    /// Settings' `SettingsScreen`.
    Settings,
}

impl Screen {
    pub const ALL: [Self; 9] = [
        Self::Sessions,
        Self::Turns,
        Self::Questions,
        Self::Typing,
        Self::Chat,
        Self::Permission,
        Self::Listening,
        Self::Pointing,
        Self::Settings,
    ];
}

/// The window that shows `screen`.
pub const fn window(screen: Screen) -> Window {
    match screen {
        // A person writes to a session in the conversation they opened
        // beside the sessions list.
        Screen::Sessions | Screen::Chat => Window::Sessions,
        // The field a written gesture opens is drawn on the answer card.
        Screen::Turns | Screen::Typing => Window::Answer,
        // srava's own grant cards stand in the consent card's stack beside
        // the agent's questions.
        Screen::Questions | Screen::Permission => Window::Consent,
        Screen::Listening => Window::Listening,
        Screen::Pointing => Window::Overlay,
        // An ordinary window a person opens from the menu bar.
        Screen::Settings => Window::Settings,
    }
}

/// A window that also draws what `screen` is shown, read-only: its page
/// takes none of that screen's actions, which stay with the window that
/// shows it (`window`). The one such reading is the conversation beside
/// the sessions list, which draws every turn of its session.
pub const fn read_beside(screen: Screen) -> Option<Window> {
    match screen {
        Screen::Turns => Some(Window::Sessions),
        Screen::Sessions
        | Screen::Questions
        | Screen::Typing
        | Screen::Chat
        | Screen::Permission
        | Screen::Listening
        | Screen::Pointing
        | Screen::Settings => None,
    }
}

/// What a window's page sends, and the screen whose component it reaches:
/// `None` for the window's own housekeeping (loaded, measured, drawn, put
/// away), which reaches no component.
pub(crate) trait Mounted {
    fn screen(&self) -> Option<Screen>;
}

/// Whether a message a page sent reaches only a screen `shown_in` shows.
/// A command drops one that does not: a page reaches only its own
/// component's actions (`surface/docs/design.md` §2).
pub(crate) fn belongs(said: &impl Mounted, shown_in: Window) -> bool {
    said.screen()
        .is_none_or(|screen| window(screen) == shown_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The design's window table (`surface/docs/design.md` §3), row by row.
    #[test]
    fn mounted_every_screen_is_in_the_window_the_design_names() {
        use Screen as S;
        use Window as W;
        let design = [
            (S::Sessions, W::Sessions),
            (S::Chat, W::Sessions),
            (S::Turns, W::Answer),
            (S::Typing, W::Answer),
            (S::Questions, W::Consent),
            (S::Permission, W::Consent),
            (S::Listening, W::Listening),
            (S::Pointing, W::Overlay),
            (S::Settings, W::Settings),
        ];
        assert_eq!(design.len(), Screen::ALL.len(), "a screen with no row");
        for (screen, shown_in) in design {
            assert_eq!(window(screen), shown_in, "{screen:?}");
        }
    }

    /// The turns alone are read beside the window that shows them, in the
    /// sessions panel; a window reading a screen is never the one its
    /// actions come from, so nothing a reading page says reaches it.
    #[test]
    fn mounted_a_screen_read_beside_takes_no_action_from_where_it_is_read() {
        for screen in Screen::ALL {
            let expected = (screen == Screen::Turns).then_some(Window::Sessions);
            assert_eq!(read_beside(screen), expected, "{screen:?}");
            if let Some(reading) = read_beside(screen) {
                assert_ne!(window(screen), reading, "{screen:?}");
            }
        }
    }

    #[test]
    fn mounted_every_window_shows_a_screen() {
        for w in Window::ALL {
            assert!(
                Screen::ALL.iter().any(|s| window(*s) == w),
                "{w:?} shows nothing"
            );
        }
    }
}
