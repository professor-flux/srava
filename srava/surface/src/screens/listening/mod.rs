//! The listening panel: what it says while a person holds the chord.
//!
//! A small window below and right of the pointer, carrying one line — the
//! words heard so far, or what srava is doing until there are any — and
//! three bars that scroll with the room. Every number here is tuned to the
//! panel's mockup.
//!
//! What it shows is Prompt Builder's `Listening`, read by `listened`; how
//! long a panel stays up is Prompt Builder's too. What is left here is the
//! panel's measures and the frame the page draws.
//!
//! **The line and the bars stop listening together.** While a person is
//! heard the line says so until words replace it, and the bars move; when
//! listening stops the bars go flat and still, and the line is the words, or
//! the note that there were none — never the standing offer to listen.

pub mod listened;

use core::fmt;

/// What the line says while the gesture listens and nothing has been heard
/// yet. Replaced by the words themselves the moment there are any.
pub const LISTENING: &str = "Srava is listening.";
/// What it says when the chord is let go having heard nothing at all.
///
/// Both halves matter. The first says the silence was noticed, so a person
/// is not left wondering whether srava was awake; the second says what
/// follows from it, because nothing is sent and no answer is ever coming.
pub const NOTHING: &str = "Nothing said. Nothing sent.";
/// What it says when the last words never arrive: the wait ran out, a last
/// pass on the words failed after the chord was let go, or the chord was
/// let go before its capture landed.
pub const NOT_SENT: &str = "Not sent.";
/// What it says when the screen could not be captured.
pub const UNAVAILABLE: &str = "Screen unavailable. Not sent.";
/// What it says when speech gave up while the chord was still held.
pub const GAVE_UP: &str = "Could not hear you. Not sent.";
/// What it says when another chord took over.
pub const CANCELLED: &str = "Cancelled.";

/// The panel's padding, left and right. `--hud-pad-x`.
pub const HUD_PAD_X: f64 = 22.0;
/// And top and bottom. `--hud-pad-y`.
pub const HUD_PAD_Y: f64 = 11.0;
/// One line of text, and the panel draws exactly one. `--hud-line`.
pub const HUD_LINE: f64 = 18.0;
/// Never narrower: the heading alone, hugged.
pub const HUD_MIN_WIDTH: f64 = 176.0;
/// Never wider: past this the words truncate from the head.
pub const HUD_MAX_WIDTH: f64 = 246.0;

/// Three bars, few enough to read at a glance and what the mockup draws.
pub const WAVE_COUNT: usize = 3;
/// A bar's width, and the least any bar is ever drawn. `--wave-bar`.
pub const WAVE_BAR: f64 = 3.0;
/// Between bars. `--wave-gap`.
pub const WAVE_GAP: f64 = 4.0;
/// Where the text column starts: the padding, the waveform, and ten points
/// between them — `22 + (3 × 3 + 2 × 4) + 10`. `--wave-rail`.
pub const WAVE_RAIL: f64 = 49.0;
/// Loudness at or below this is the floor: a quiet room with the microphone
/// open.
pub const WAVE_FLOOR_DB: f32 = -50.0;

/// What the host should do after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Hang the panel from the pointer as it is now, and draw it. A panel
    /// already up is moved: this is a new gesture.
    Appear,
    /// Draw it again where it is.
    Redraw,
    /// Take it down.
    Hide,
    /// Nothing changed that is drawn.
    Still,
}

/// One drawing of the panel.
#[derive(Clone, PartialEq)]
pub struct Frame {
    /// The one line the panel draws: the words heard so far, or [`LISTENING`]
    /// until there are any. Which of the two it is, is decided here and not
    /// by the page — the page has no way to know whether a microphone
    /// is open, and a line saying srava is listening when it is not is the
    /// one thing this panel must never do.
    ///
    /// Whole. Truncating from the head is the page's, because only the page
    /// knows how much fits; nothing here shortens what was heard.
    pub line: String,
    /// Each bar's height in pixels, never less than `WAVE_BAR`.
    pub bars: [f64; WAVE_COUNT],
    /// Whether the gesture is listening.
    pub open: bool,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never the line itself: it is a person's speech as soon as there
        // is any.
        f.debug_struct("Frame")
            .field("bars", &self.bars)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// Loudness to bar height, 0 to 1.
///
/// Decibels, because speech covers a wide dynamic range and linear amplitude
/// spends nearly all of it in the bottom tenth of the scale. Floored at
/// `WAVE_FLOOR_DB`, so a quiet room is the floor rather than a flicker.
pub fn bar(peak: f32) -> f32 {
    if peak.is_nan() || peak <= 0.0 {
        return 0.0;
    }
    let decibels = 20.0 * peak.log10();
    ((decibels - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0)
}

/// A bar's height in pixels, never thinner than a bar is wide.
///
/// Silence is a row of dots that still scrolls, which reads as "on, and
/// hearing nothing" — a bar that fell to nothing would read as "dead".
pub fn thickness(bar: f32) -> f64 {
    (f64::from(bar) * HUD_LINE).max(WAVE_BAR)
}

/// The panel's size for a line of this natural width.
///
/// `rail + min(line, room) + pad`, floored at `HUD_MIN_WIDTH` and, through
/// `room`, capped at `HUD_MAX_WIDTH`. Always one line tall: the height is the
/// one thing about this panel that never moves, so a line growing word by
/// word widens it and never makes it taller. A width that cannot be ordered
/// counts as nothing, which is the floor.
pub fn extent(line: f64) -> (f64, f64) {
    let room = HUD_MAX_WIDTH - WAVE_RAIL - HUD_PAD_X;
    let content = if line.is_nan() {
        0.0
    } else {
        line.clamp(0.0, room)
    };
    // Rounded up. The page measures a fractional width and the window takes
    // a whole one, so a line 118.4 wide in a window 118 wide loses its first
    // character — for the moment before the next measurement, and for good
    // once the panel is at its widest. A pixel of slack costs nothing and a
    // pixel short is a clipped word.
    let content = content.ceil();
    let width = (WAVE_RAIL + content + HUD_PAD_X).max(HUD_MIN_WIDTH);
    (width, HUD_LINE + HUD_PAD_Y * 2.0)
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "the values compared are the constants above and sums of them, \
              exact in f64"
)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_is_decibels_floored_at_minus_fifty() {
        assert_eq!(bar(1.0), 1.0, "full scale");
        assert_eq!(bar(2.0), 1.0, "past full scale is still full");
        assert!(
            (bar(10f32.powf(-25.0 / 20.0)) - 0.5).abs() < 1e-4,
            "-25 dBFS is half"
        );
        assert!(
            bar(10f32.powf(-50.0 / 20.0)) < 1e-4,
            "-50 dBFS is the floor"
        );
        assert_eq!(bar(1e-6), 0.0, "below the floor is the floor");
        assert_eq!(bar(0.0), 0.0);
        assert_eq!(bar(f32::NAN), 0.0);
    }

    #[test]
    fn silence_is_a_flat_line_not_nothing() {
        assert_eq!(thickness(0.0), WAVE_BAR);
        assert_eq!(thickness(1.0), HUD_LINE);
    }

    #[test]
    fn the_rail_is_the_padding_the_waveform_and_ten() {
        #[expect(clippy::cast_precision_loss, reason = "three, exactly representable")]
        let count = WAVE_COUNT as f64;
        assert_eq!(
            WAVE_RAIL,
            HUD_PAD_X + count * WAVE_BAR + (count - 1.0) * WAVE_GAP + 10.0
        );
    }

    #[test]
    fn the_width_is_the_rail_plus_the_line_plus_padding() {
        // Both between the floor and the cap: `WAVE_RAIL + 100 + HUD_PAD_X`
        // is 171, under `HUD_MIN_WIDTH`, and a line past 175 meets
        // `HUD_MAX_WIDTH`; either would be testing a bound instead.
        assert_eq!(extent(150.0).0, WAVE_RAIL + 150.0 + HUD_PAD_X);
        assert_eq!(extent(170.0).0, WAVE_RAIL + 170.0 + HUD_PAD_X);
    }

    #[test]
    fn the_width_is_floored_at_176() {
        assert_eq!(extent(50.0).0, HUD_MIN_WIDTH);
        assert_eq!(extent(f64::NAN).0, HUD_MIN_WIDTH);
    }

    #[test]
    fn the_width_is_capped_at_246() {
        assert_eq!(extent(5_000.0).0, HUD_MAX_WIDTH);
        assert_eq!(extent(f64::INFINITY).0, HUD_MAX_WIDTH);
    }

    /// The height is the one thing about this panel that never moves: a
    /// line growing word by word widens it and never makes it taller.
    #[test]
    fn the_height_is_one_line_whatever_the_line_says() {
        let tall = HUD_LINE + HUD_PAD_Y * 2.0;
        assert_eq!(extent(0.0).1, tall);
        assert_eq!(extent(100.0).1, tall);
        assert_eq!(extent(5_000.0).1, tall, "even truncated, one line");
    }
}
