//! A card's size, from what its page measured.

use tracing::warn;

/// The least a card's window is ever made: a floor on a wire value, not a
/// size anything is drawn at. It keeps a page that measures too little from
/// shrinking its window out of sight; the window is built at it and grows
/// to what the page measures.
pub(crate) const CARD_FLOOR_HEIGHT: f64 = 48.0;

/// The room a painted panel's shadow, the design system's `shadow-xl`,
/// reaches past the panel's sides: its widest layer, blur 25 less spread 5.
/// The page draws the shadow in this room on every host, so a window that
/// holds a painted panel is this much wider on each side. `--shadow-side`.
pub(crate) const SHADOW_SIDE: f64 = 20.0;

/// The room the same shadow reaches below a panel: that layer's offset 20,
/// blur 25, less spread 5. Above the panel its offset carries it clear, so
/// a panel hung from the top of the screen keeps its top edge there and has
/// no room above. `--shadow-below`.
pub(crate) const SHADOW_BELOW: f64 = 40.0;

/// A painted panel's window: the panel's `size` and its shadow's room.
pub(crate) fn with_shadow((width, height): (f64, f64)) -> (f64, f64) {
    (width + 2.0 * SHADOW_SIDE, height + SHADOW_BELOW)
}

/// A card's size from what its page measured.
///
/// The card's own width, always: it is a token, and a page that measured
/// another is warned about rather than obeyed. The height as measured, held
/// between the floor and `ceiling` — too short clips what is read, too
/// tall leaves an invisible window taking the pointer — applied to a
/// `f64` off a wire. `None` for a height that cannot be ordered, which keeps the
/// window at the size it has.
pub(crate) fn card_size(
    measured_width: f64,
    height: f64,
    width: f64,
    ceiling: f64,
) -> Option<(f64, f64)> {
    if !height.is_finite() {
        return None;
    }
    if (measured_width - width).abs() > 1.0 {
        warn!(
            measured_width,
            width, "a card laid itself out at a width other than its own; the window keeps its own"
        );
    }
    Some((width, height.clamp(CARD_FLOOR_HEIGHT, ceiling)))
}

#[cfg(test)]
mod tests {
    use super::{CARD_FLOOR_HEIGHT, SHADOW_BELOW, SHADOW_SIDE, card_size, with_shadow};
    use crate::surfaces::answer::ANSWER_MAX_HEIGHT;
    use crate::surfaces::consent::CONSENT_WIDTH;

    #[test]
    fn a_card_is_the_height_it_measured() {
        assert_eq!(
            card_size(420.0, 212.5, CONSENT_WIDTH, f64::INFINITY),
            Some((CONSENT_WIDTH, 212.5))
        );
    }

    #[test]
    fn a_card_outside_its_range_is_held_to_it() {
        assert_eq!(
            card_size(420.0, 0.0, CONSENT_WIDTH, ANSWER_MAX_HEIGHT),
            Some((CONSENT_WIDTH, CARD_FLOOR_HEIGHT))
        );
        assert_eq!(
            card_size(420.0, 1e12, CONSENT_WIDTH, ANSWER_MAX_HEIGHT),
            Some((CONSENT_WIDTH, ANSWER_MAX_HEIGHT))
        );
    }

    #[test]
    fn a_card_height_that_is_not_a_number_moves_nothing() {
        assert_eq!(
            card_size(420.0, f64::NAN, CONSENT_WIDTH, ANSWER_MAX_HEIGHT),
            None
        );
        assert_eq!(
            card_size(420.0, f64::INFINITY, CONSENT_WIDTH, ANSWER_MAX_HEIGHT),
            None
        );
    }

    #[test]
    fn a_card_keeps_its_own_width_whatever_the_page_measured() {
        assert_eq!(
            card_size(333.0, 100.0, CONSENT_WIDTH, ANSWER_MAX_HEIGHT),
            Some((CONSENT_WIDTH, 100.0))
        );
    }

    #[test]
    fn a_painted_panels_window_holds_its_shadow_beside_and_below_it() {
        assert_eq!(
            with_shadow((316.0, 400.0)),
            (316.0 + 2.0 * SHADOW_SIDE, 400.0 + SHADOW_BELOW)
        );
    }
}
