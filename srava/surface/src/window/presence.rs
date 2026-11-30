//! Whether a window is on screen, and what a message about it should move.
//!
//! A window that has just been told to draw something is not yet the size of
//! it: the page lays the drawing out and reports what it measured, and only
//! then does the window take that size. So a window appears on the
//! measurement that follows a draw and never on the draw — shown at the
//! draw, it would flash at the last drawing's size.

/// Where a window is in its appearing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Presence {
    #[default]
    Hidden,
    /// Drawn into, and waiting for the page to say how big.
    Arriving,
    Up,
}

/// What to do to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    Nothing,
    /// Size it, place it, and bring it forward.
    Appear,
    /// Size it where it is.
    Resize,
    /// Take it down.
    Leave,
}

impl Presence {
    /// Whether the window is up, or about to be.
    pub(crate) const fn is_showing(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// Whether the window has appeared: measured, not merely drawn into.
    pub(crate) fn is_up(self) -> bool {
        self == Self::Up
    }

    /// Something was drawn into the window.
    pub(crate) fn drawn(&mut self) {
        if *self == Self::Hidden {
            *self = Self::Arriving;
        }
    }

    /// The page reported what it measured.
    pub(crate) fn measured(&mut self) -> Move {
        match *self {
            // A measurement for a drawing already taken down.
            Self::Hidden => Move::Nothing,
            Self::Arriving => {
                *self = Self::Up;
                Move::Appear
            }
            Self::Up => Move::Resize,
        }
    }

    /// The window has nothing left to show.
    pub(crate) fn left(&mut self) -> Move {
        let was = std::mem::take(self);
        if was == Self::Up {
            Move::Leave
        } else {
            Move::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_appears_on_the_measurement_after_a_draw_not_on_the_draw() {
        let mut presence = Presence::default();
        presence.drawn();
        assert!(presence.is_showing());
        assert!(!presence.is_up(), "up before it was measured");
        assert_eq!(presence, Presence::Arriving, "shown at the draw");
        assert_eq!(presence.measured(), Move::Appear);
        assert!(presence.is_up());
    }

    #[test]
    fn a_second_measurement_resizes_rather_than_reappears() {
        let mut presence = Presence::default();
        presence.drawn();
        presence.measured();
        presence.drawn();
        assert_eq!(presence.measured(), Move::Resize);
    }

    #[test]
    fn a_measurement_for_a_window_that_is_not_drawn_moves_nothing() {
        let mut presence = Presence::default();
        assert_eq!(presence.measured(), Move::Nothing);
    }

    #[test]
    fn leaving_a_window_that_never_appeared_moves_nothing() {
        let mut presence = Presence::default();
        presence.drawn();
        assert_eq!(presence.left(), Move::Nothing);
        assert_eq!(
            presence.measured(),
            Move::Nothing,
            "a late measurement brought it back"
        );
    }

    #[test]
    fn leaving_a_window_that_is_up_takes_it_down() {
        let mut presence = Presence::default();
        presence.drawn();
        presence.measured();
        assert_eq!(presence.left(), Move::Leave);
        assert_eq!(presence, Presence::Hidden);
        assert!(!presence.is_showing());
    }
}
