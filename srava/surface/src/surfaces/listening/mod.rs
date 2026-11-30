//! Prompt Builder's `ListeningScreen`, against a real window.
//!
//! What the panel says is Prompt Builder's `Listening`, read by
//! `screens::listening::listened`; how long it stays up is Prompt
//! Builder's too. What lives here is the window the result goes to.
//!
//! The panel and the window's presence change together, under one lock.
//! Held apart, a hide and a new gesture's appearance can interleave so that
//! the panel is open and the window believes it is gone — invisible for the
//! whole gesture. The window is touched after the lock is released.

pub(crate) mod contract;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::screens::listening::listened::Listened;
use crate::screens::listening::{self as rule, Frame, Step};

use self::contract::{ListeningFrame, ListeningTold};
use crate::bridge::page::Page;
use crate::window::presence::{Move, Presence};
use crate::window::spec::Spec;
use crate::window::surface::Surface;

/// What the listening window is: its label, its page, and its title.
pub(crate) const SPEC: Spec = Spec {
    label: crate::table::Window::Listening.label(),
    page: "listening.html",
    title: "srava — listening",
};

/// Draws the listening panel.
pub(crate) struct ListeningPresent {
    surface: Arc<Surface>,
    /// The panel's page, told only what the listening panel can be told.
    page: Page<ListeningTold>,
    panel: Mutex<Panel>,
}

/// The type and nothing else: the panel holds a person's words.
impl fmt::Debug for ListeningPresent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListeningPresent").finish_non_exhaustive()
    }
}

/// What the panel shows and whether its window is up, as one value.
#[derive(Debug, Default)]
struct Panel {
    listened: Listened,
    presence: Presence,
}

/// What the window is to do, decided under the lock and done after it.
#[derive(Debug, PartialEq)]
enum Act {
    Nothing,
    /// Fix the anchor at the pointer, and draw.
    Appear(Frame),
    Draw(Frame),
    Hide,
}

impl Panel {
    /// Prompt Builder's whole value, and what it means for the window.
    fn listened(&mut self, listening: &srava_prompt_builder::Listening) -> Act {
        match self.listened.show(listening) {
            (Step::Appear, Some(frame)) => {
                self.presence.drawn();
                Act::Appear(frame)
            }
            (Step::Redraw, Some(frame)) => Act::Draw(frame),
            (Step::Hide, _) if self.presence.left() == Move::Leave => Act::Hide,
            _ => Act::Nothing,
        }
    }
}

impl ListeningPresent {
    pub(crate) fn new(surface: Arc<Surface>) -> Self {
        Self {
            page: Page::new(Arc::clone(&surface)),
            surface,
            panel: Mutex::new(Panel::default()),
        }
    }

    /// Sends the latest of each kind again, for a page that has just loaded.
    pub(crate) fn resend(&self) {
        self.page.resend();
    }

    /// The page measured its line, so the window can be the panel's size and
    /// hang where it belongs.
    pub(crate) fn span(&self, line: f64) {
        let size = rule::extent(line);
        let step = self
            .panel
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .presence
            .measured();
        match step {
            Move::Appear => self.surface.hang_from_pointer(size, true),
            Move::Resize => self.surface.hang_from_pointer(size, false),
            Move::Nothing | Move::Leave => {}
        }
    }
}

/// Prompt Builder's `ListeningScreen`. The panel is hung from the pointer
/// when it appears, which is on the chord's down edge: that is `near`, read
/// by the window itself rather than converted into the platform's
/// coordinates.
impl srava_prompt_builder::ListeningScreen for ListeningPresent {
    fn show(&self, listening: srava_prompt_builder::Listening) {
        let act = self
            .panel
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .listened(&listening);
        match act {
            Act::Appear(frame) => {
                // The anchor is fixed here, when the panel appears, and not
                // again until the next gesture's.
                self.surface.remember_pointer();
                self.page
                    .send(ListeningTold::Frame(ListeningFrame::of(&frame)));
            }
            Act::Draw(frame) => self
                .page
                .send(ListeningTold::Frame(ListeningFrame::of(&frame))),
            Act::Hide => self.surface.hide(),
            Act::Nothing => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(level: f32) -> srava_prompt_builder::Listening {
        srava_prompt_builder::Listening::Open {
            words: None,
            level: srava_prompt_builder::Loudness::new(level),
            near: srava_prompt_builder::Point::new(0, 0),
        }
    }

    fn heard() -> srava_prompt_builder::Listening {
        srava_prompt_builder::Listening::Heard {
            words: srava_prompt_builder::Text::new("what is this"),
            near: srava_prompt_builder::Point::new(0, 0),
        }
    }

    /// A panel appears, is measured, is hidden, and a new gesture's panel is
    /// shown again rather than opening in a window that believes it is gone.
    #[test]
    fn prompt_builders_panel_comes_down_and_goes_up_again() {
        let mut panel = Panel::default();
        assert!(matches!(panel.listened(&open(0.5)), Act::Appear(_)));
        assert_eq!(panel.presence.measured(), Move::Appear);
        assert_eq!(
            panel.listened(&srava_prompt_builder::Listening::Hidden),
            Act::Hide
        );
        assert!(matches!(panel.listened(&open(0.2)), Act::Appear(_)));
        assert_eq!(
            panel.presence.measured(),
            Move::Appear,
            "the new gesture's panel was never shown"
        );
    }

    /// A new gesture while the last one's words still linger moves the
    /// window it is already in, from the new pointer, rather than bringing
    /// it up a second time.
    #[test]
    fn a_new_gesture_over_a_lingering_panel_moves_the_window_it_is_in() {
        let mut panel = Panel::default();
        assert!(matches!(panel.listened(&open(0.5)), Act::Appear(_)));
        assert_eq!(panel.presence.measured(), Move::Appear);
        assert!(matches!(panel.listened(&heard()), Act::Draw(_)));
        assert!(matches!(panel.listened(&open(0.5)), Act::Appear(_)));
        assert_eq!(panel.presence.measured(), Move::Resize);
    }

    /// A panel hidden before it was ever measured never showed, so there is
    /// no window to take down and a late measurement brings nothing back.
    #[test]
    fn a_panel_hidden_before_it_was_measured_stays_down() {
        let mut panel = Panel::default();
        assert!(matches!(panel.listened(&open(0.5)), Act::Appear(_)));
        assert_eq!(
            panel.listened(&srava_prompt_builder::Listening::Hidden),
            Act::Nothing
        );
        assert_eq!(panel.presence.measured(), Move::Nothing);
    }
}
