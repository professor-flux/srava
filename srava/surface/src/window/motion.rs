//! Where a card's window is in its motion, and which motion's ending still
//! counts.
//!
//! A card drops in and lifts out over time, and either can be asked for while
//! the other is still running: a question answered, and the next one asked
//! before the first card has cleared the screen. A card also resizes while it
//! drops, as its page settles. Every motion — a drop, each resize made while
//! the card settles, a lift — takes a new epoch. A lift's ending is acted on
//! only while it is still the latest motion, so a lift that finishes after a
//! newer drop began leaves the card that just arrived where it is. A card
//! rests only once every frame animation begun on it has ended, so a resize
//! is set directly only on a card that is truly still.
//!
//! Decided on the main thread, in the same task that moves the window, so a
//! decision and the motion it describes can never be taken in different
//! orders. A card is logically gone from the moment its lift is decided:
//! nothing decided after it hands it the keyboard or brings it forward.
//!
//! Pure, so the rules are tests on any host.

/// A card's size, in points.
pub(crate) type Size = (f64, f64);

/// Where the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    /// Off screen, or never shown.
    #[default]
    Down,
    /// A frame animation toward where it rests is in flight: the drop, or a
    /// resize made during it.
    Settling,
    /// Where it rests, with nothing in flight.
    Resting,
    /// On its way off; logically gone already.
    Lifting,
}

/// Which motion an ending belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Epoch(u64);

/// How a card takes a new size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resize {
    /// Truly at rest — every frame animation begun on it has ended: the
    /// frame is set directly.
    Direct,
    /// Something is still in flight: it animates along the drop's curve,
    /// and its own ending is one the card waits for.
    Travel(Epoch),
    /// The size it already has: nothing to do. An animation to where the
    /// window is already going can end at once and let the card rest early,
    /// and a frame set directly under a drop snaps it into place.
    Unchanged,
    /// Down or leaving: there is nothing to resize.
    Nothing,
}

/// A card's window, in motion or at rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Motion {
    epoch: u64,
    phase: Phase,
    /// The frame animations begun and not yet ended, by epoch: the drop's,
    /// and each resize's that travelled with it.
    in_flight: Vec<u64>,
    /// The size last applied, by the drop or by a resize.
    size: Option<Size>,
}

impl Motion {
    /// A drop to `size` begins — from wherever the window is, a lift in
    /// flight included. Every lift before it stops counting.
    pub(crate) fn dropping(&mut self, size: Size) -> Epoch {
        self.phase = Phase::Settling;
        self.size = Some(size);
        self.animating()
    }

    /// A new size, asked for while the card is up.
    pub(crate) fn resizing(&mut self, size: Size) -> Resize {
        if !self.is_up() {
            return Resize::Nothing;
        }
        if self.size == Some(size) {
            return Resize::Unchanged;
        }
        self.size = Some(size);
        if self.phase == Phase::Resting && self.in_flight.is_empty() {
            return Resize::Direct;
        }
        self.phase = Phase::Settling;
        Resize::Travel(self.animating())
    }

    /// The frame animation that began at `epoch` — a drop or a resize — has
    /// ended. The card rests once none is left in flight.
    pub(crate) fn landed(&mut self, epoch: Epoch) {
        self.in_flight.retain(|begun| *begun != epoch.0);
        if self.phase == Phase::Settling && self.in_flight.is_empty() {
            self.phase = Phase::Resting;
        }
    }

    /// A lift begins, or `None` for a card that is down or leaving already:
    /// there is nothing to lift.
    pub(crate) fn lifting(&mut self) -> Option<Epoch> {
        if !self.is_up() {
            return None;
        }
        self.phase = Phase::Lifting;
        Some(self.next())
    }

    /// The lift that began at `epoch` has ended. Whether the window goes
    /// off screen: not if a drop has begun since, which must end fully
    /// shown.
    pub(crate) fn gone(&mut self, epoch: Epoch) -> bool {
        let still_leaving = self.is_current(epoch) && self.phase == Phase::Lifting;
        if still_leaving {
            self.phase = Phase::Down;
            // Off screen: an ending still to come belongs to a card that is
            // no longer there.
            self.in_flight.clear();
        }
        still_leaving
    }

    /// Whether the card is up, or on its way — never while it is leaving.
    pub(crate) fn is_up(&self) -> bool {
        matches!(self.phase, Phase::Settling | Phase::Resting)
    }

    /// Whether the card is up with nothing in flight.
    #[cfg_attr(
        not(any(target_os = "macos", test)),
        expect(dead_code, reason = "read by the diagnostics, which only macOS has")
    )]
    pub(crate) fn is_resting(&self) -> bool {
        self.phase == Phase::Resting
    }

    /// Whether `epoch` is the latest motion asked of this card.
    pub(crate) fn is_current(&self, epoch: Epoch) -> bool {
        epoch.0 == self.epoch
    }

    /// A new epoch for a frame animation, counted in flight until it ends.
    fn animating(&mut self) -> Epoch {
        let epoch = self.next();
        self.in_flight.push(epoch.0);
        epoch
    }

    fn next(&mut self) -> Epoch {
        self.epoch += 1;
        Epoch(self.epoch)
    }
}

/// An epoch's number, for a log line.
impl core::fmt::Display for Epoch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Size = (420.0, 120.0);
    const TALL: Size = (420.0, 240.0);
    const TALLER: Size = (420.0, 300.0);

    fn settling(motion: &Motion) -> bool {
        motion.phase == Phase::Settling
    }

    #[test]
    fn a_card_lifted_goes_off_screen_once_the_lift_ends() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        motion.landed(drop);
        let lift = motion.lifting().expect("an up card lifts");
        assert!(motion.gone(lift));
        assert!(!motion.is_up());
    }

    #[test]
    fn a_card_is_gone_the_moment_it_is_lifted_not_when_it_is_off_screen() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        motion.landed(drop);
        motion.lifting().expect("an up card lifts");
        assert!(
            !motion.is_up(),
            "a leaving card could still be handed the keyboard"
        );
    }

    #[test]
    fn a_card_dropped_again_mid_lift_is_not_taken_down_by_the_old_lift() {
        let mut motion = Motion::default();
        let first = motion.dropping(SMALL);
        let lift = motion.lifting().expect("an up card lifts");
        let again = motion.dropping(SMALL);
        assert!(
            !motion.gone(lift),
            "the old lift hid the card that just arrived"
        );
        assert!(motion.is_up());
        motion.landed(first);
        motion.landed(again);
        assert!(motion.is_resting());
    }

    #[test]
    fn the_first_drop_landing_after_a_second_began_does_not_end_the_second() {
        let mut motion = Motion::default();
        let first = motion.dropping(SMALL);
        motion.lifting().expect("an up card lifts");
        motion.dropping(SMALL);
        motion.landed(first);
        assert!(
            settling(&motion),
            "the first drop's ending ended the second"
        );
    }

    #[test]
    fn only_the_latest_of_two_lifts_takes_the_card_down() {
        let mut motion = Motion::default();
        motion.dropping(SMALL);
        let first = motion.lifting().expect("an up card lifts");
        motion.dropping(SMALL);
        let second = motion.lifting().expect("an up card lifts");
        assert!(!motion.gone(first));
        assert!(motion.gone(second));
    }

    #[test]
    fn a_drop_landing_after_its_card_was_lifted_does_not_bring_it_back() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        motion.lifting().expect("a dropping card lifts");
        motion.landed(drop);
        assert!(!motion.is_up());
    }

    #[test]
    fn a_card_that_is_down_or_leaving_has_nothing_to_lift() {
        let mut motion = Motion::default();
        assert_eq!(motion.lifting(), None);
        motion.dropping(SMALL);
        motion.lifting().expect("an up card lifts");
        assert_eq!(motion.lifting(), None, "a second lift restarted the first");
    }

    #[test]
    fn a_landed_drop_superseded_by_a_resize_is_still_settling() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        let Resize::Travel(_) = motion.resizing(TALL) else {
            panic!("a resize during the drop did not travel with it");
        };
        motion.landed(drop);
        assert!(settling(&motion), "the drop's ending cut the resize short");
        assert_eq!(
            motion.resizing(TALLER),
            Resize::Travel(Epoch(3)),
            "a resize under a frame animation still in flight was set directly"
        );
    }

    #[test]
    fn a_card_rests_only_once_every_animation_begun_on_it_has_ended() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        let Resize::Travel(first) = motion.resizing(TALL) else {
            panic!("a resize during the drop did not travel with it");
        };
        let Resize::Travel(second) = motion.resizing(TALLER) else {
            panic!("a resize during the drop did not travel with it");
        };
        // The latest ends first — an animation that had nowhere new to go —
        // while the drop is still carrying the card down.
        motion.landed(second);
        assert!(settling(&motion), "the card rested with its drop in flight");
        assert_ne!(
            motion.resizing(SMALL),
            Resize::Direct,
            "a card still dropping was set directly: it snaps into place"
        );
        motion.landed(first);
        motion.landed(drop);
        assert!(settling(&motion), "the last resize is still in flight");
    }

    /// The Mac report: a question card that did not drop. Its page measures
    /// at once, after a frame and once the fonts settle, and all three are
    /// usually the same size — so the two after the drop must move nothing,
    /// neither animating to where it is already going nor setting it there.
    #[test]
    fn a_resize_to_the_size_a_card_already_has_moves_nothing() {
        let mut motion = Motion::default();
        let drop = motion.dropping(SMALL);
        assert_eq!(motion.resizing(SMALL), Resize::Unchanged);
        assert_eq!(motion.resizing(SMALL), Resize::Unchanged);
        assert!(
            settling(&motion),
            "an unchanged size let the drop rest early"
        );
        motion.landed(drop);
        assert!(motion.is_resting());
        assert_eq!(motion.resizing(SMALL), Resize::Unchanged);
        assert_eq!(motion.resizing(TALL), Resize::Direct);
        assert_eq!(motion.resizing(TALL), Resize::Unchanged);
    }

    #[test]
    fn a_card_at_rest_is_resized_directly_and_a_leaving_one_not_at_all() {
        let mut motion = Motion::default();
        assert_eq!(motion.resizing(SMALL), Resize::Nothing);
        let drop = motion.dropping(SMALL);
        motion.landed(drop);
        assert_eq!(motion.resizing(TALL), Resize::Direct);
        motion.lifting().expect("an up card lifts");
        assert_eq!(motion.resizing(SMALL), Resize::Nothing);
    }

    /// A drop's ending that never came — the card was taken off screen
    /// under it — holds nothing up for the card's next appearance.
    #[test]
    fn an_ending_lost_with_a_card_taken_off_screen_is_not_waited_for() {
        let mut motion = Motion::default();
        motion.dropping(SMALL);
        let lift = motion.lifting().expect("an up card lifts");
        assert!(motion.gone(lift));
        let drop = motion.dropping(TALL);
        motion.landed(drop);
        assert!(motion.is_resting());
    }
}
