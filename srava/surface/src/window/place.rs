//! Where a surface's window goes, as arithmetic.
//!
//! In each platform's own screen convention, converted nowhere, because
//! that is what every number here is read from and written back to:
//!
//! - `hud`, `card`, `lifted`: `AppKit`'s points — a bottom-left origin, y
//!   growing upward, one space across every display (`NSEvent::mouseLocation`,
//!   `NSScreen::visibleFrame`, `NSWindow::setFrame`), used by `appkit.rs`.
//! - `hud_top_left`, `card_top_left`, `lifted_top_left`: Hyprland's logical
//!   pixels — a top-left origin, y growing downward (`hyprctl cursorpos`,
//!   `monitors`, `movewindowpixel`), used by `window::surface` on Linux.
//!
//! Nothing here leaves this file and the one platform module that reads it
//! (`surface/docs/conventions.md`, The windows: placement rules are pure, in
//! the platform's own convention). `Point<S>` is not used because neither of
//! the two spaces it is sealed at is either of these.
//!
//! Pure, so every placement rule is a test on any host.

use super::size::SHADOW_BELOW;

/// How far right of the pointer the listening panel's left edge sits. Clears
/// the arrow's tail and no more, so the panel reads as part of the cursor.
pub(crate) const HUD_OFFSET_X: f64 = 14.0;
/// And how far below it the panel's top edge sits — negative because y grows
/// upward here. Below, so it never covers what the pointer is aimed at.
pub(crate) const HUD_OFFSET_Y: f64 = -24.0;
/// The least distance between the panel and any edge of the usable screen.
pub(crate) const HUD_MARGIN: f64 = 8.0;

/// How far below the top of the usable screen a card settles. The menu bar
/// and the notch are already outside the visible frame, so this measures
/// from a top edge every Mac has.
pub(crate) const CARD_DROP: f64 = 8.0;

/// The sessions panel's peek: a square handle this size, hung under the
/// notch, saying something comes down from there. Generated into the page
/// as `--peek-handle`.
pub(crate) const PEEK: f64 = 36.0;

/// How wide the top-centre strip that stands in for the notch is, on a
/// screen with none. About a notch's width, so the gesture is the same on
/// every Mac.
pub(crate) const NOTCHLESS_WIDTH: f64 = 200.0;

/// The least height the notch strip reaches down from the top edge, for a
/// screen whose menu bar is hidden — a full-screen application's.
pub(crate) const NOTCH_REACH: f64 = 4.0;

/// How far the pointer may stray outside the notch strip before a peek is
/// put away, so a hand that wavers on the edge does not flicker it.
pub(crate) const PEEK_SLACK: f64 = 16.0;

/// Where a card stops: at rest, or peeking under the notch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Stop {
    #[default]
    Rest,
    Peek,
}

/// A rectangle in one platform's screen convention (module doc).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Rect {
    pub(crate) const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) fn max_x(self) -> f64 {
        self.x + self.width
    }

    pub(crate) fn max_y(self) -> f64 {
        self.y + self.height
    }

    /// Whether a point is on this rectangle, edges included — a pointer at
    /// the very top of a screen reports that screen's `max_y`.
    ///
    pub(crate) fn contains(self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x <= self.max_x() && y >= self.y && y <= self.max_y()
    }
}

/// The listening panel's frame, hung from `pointer` and kept wholly on the
/// usable part of the pointer's screen.
///
/// The top-left corner is the anchor, so a taller panel grows downward and
/// the heading does not crawl up the screen as a person speaks. Clamped
/// floor first, then ceiling, so a panel wider than the screen is flush
/// with its far edge rather than off it.
pub(crate) fn hud(pointer: (f64, f64), size: (f64, f64), visible: Rect) -> Rect {
    let (width, height) = size;
    let left = pointer.0 + HUD_OFFSET_X;
    let top = pointer.1 + HUD_OFFSET_Y;
    let x = left
        .max(visible.x + HUD_MARGIN)
        .min(visible.max_x() - width - HUD_MARGIN);
    let y = (top - height)
        .max(visible.y + HUD_MARGIN)
        .min(visible.max_y() - height - HUD_MARGIN);
    Rect::new(x, y, width, height)
}

/// A card's resting frame: horizontally centred on the usable part of the
/// screen, its top `CARD_DROP` below that part's top.
///
/// A card taller than the screen is held on it, so its buttons can never be
/// pushed below the bottom edge — which would be hiding a way to decline, a
/// consent problem rather than a layout one.
pub(crate) fn card(size: (f64, f64), visible: Rect) -> Rect {
    let (width, height) = size;
    let height = height.min(visible.height - CARD_DROP * 2.0).max(0.0);
    Rect::new(
        visible.x + (visible.width - width) / 2.0,
        visible.max_y() - height - CARD_DROP,
        width,
        height,
    )
}

/// A card's frame at `stop`: at rest (`card`), or peeking — hung whole,
/// centred, from the top of the usable screen: the menu bar's lower edge,
/// which on a Mac with a notch is the notch's. A peek is the size of its
/// handle, `PEEK` square.
pub(crate) fn stopped(size: (f64, f64), visible: Rect, stop: Stop) -> Rect {
    match stop {
        Stop::Rest => card(size, visible),
        Stop::Peek => {
            let (width, height) = size;
            Rect::new(
                visible.x + (visible.width - width) / 2.0,
                visible.max_y() - height,
                width,
                height,
            )
        }
    }
}

/// Where a peek settling to rest starts: already its resting size and
/// column, its bottom edge where the lip's was (y-up). What comes down is
/// then the whole card sliding from under the notch — the window server
/// moving pixels already drawn — never a small window stretching open with
/// its page laid out again on every frame.
pub(crate) fn unfurled(lip: Rect, resting: Rect) -> Rect {
    Rect::new(resting.x, lip.y, resting.width, resting.height)
}

/// The centred strip of `frame`, `reach` wide, from its top down to the
/// shadow's room below (`size::SHADOW_BELOW`): where a window holding a
/// painted panel takes the pointer, letting it through to what is beneath
/// everywhere else — beside the panel, and under it where only its shadow
/// is drawn.
pub(crate) fn within(frame: Rect, reach: f64) -> Rect {
    let reach = reach.min(frame.width);
    let below = SHADOW_BELOW.min(frame.height);
    Rect::new(
        frame.x + (frame.width - reach) / 2.0,
        frame.y + below,
        reach,
        frame.height - below,
    )
}

/// The same strip as [`within`], in the window's own top-left coordinates
/// from its `size` alone: the input region a window holding a painted panel
/// is given on Linux (`platform::hyprland::take_pointer_only`), where a
/// region, not a pointer read, is what lets the shadow's room through.
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "only Linux shapes a window's input")
)]
pub(crate) fn input_region(size: (f64, f64), reach: f64) -> Rect {
    let (width, height) = size;
    let reach = reach.min(width);
    Rect::new(
        (width - reach) / 2.0,
        0.0,
        reach,
        (height - SHADOW_BELOW).max(0.0),
    )
}

/// Where a person reaches for the sessions panel: the notch, as the strip
/// between the screen's two auxiliary top areas, from the top edge down to
/// the usable screen, widened to the panel's `width` and deepened by the
/// peek's lip so the pointer over a peek is still at the notch.
///
/// `sides` is the two areas either side of the notch, `None` on a screen
/// with no notch, where a strip `NOTCHLESS_WIDTH` wide at the top centre
/// stands in for it.
pub(crate) fn notch(frame: Rect, visible: Rect, sides: Option<(Rect, Rect)>, width: f64) -> Rect {
    let (left, right) = match sides {
        Some((left, right)) if right.x > left.max_x() => (left.max_x(), right.x),
        _ => {
            let middle = frame.x + frame.width / 2.0;
            (
                middle - NOTCHLESS_WIDTH / 2.0,
                middle + NOTCHLESS_WIDTH / 2.0,
            )
        }
    };
    let middle = f64::midpoint(left, right);
    let half = ((right - left).max(width)) / 2.0;
    let bottom = visible.max_y().min(frame.max_y() - NOTCH_REACH) - PEEK;
    Rect::new(middle - half, bottom, half * 2.0, frame.max_y() - bottom)
}

/// Whether the pointer is at the notch: on `zone`, or — while the panel
/// already peeks — within `PEEK_SLACK` of it.
pub(crate) fn at_notch(pointer: (f64, f64), zone: Rect, peeking: bool) -> bool {
    let slack = if peeking { PEEK_SLACK } else { 0.0 };
    Rect::new(
        zone.x - slack,
        zone.y - slack,
        zone.width + slack * 2.0,
        // Nothing is above the top edge to stray into.
        zone.height + slack,
    )
    .contains(pointer)
}

/// Where a card is when it is not on screen: the same place, raised until it
/// is wholly above the screen's top edge — the frame's, not the visible
/// frame's, so its shadow clears the menu bar too.
pub(crate) fn lifted(resting: Rect, screen: Rect) -> Rect {
    Rect::new(
        resting.x,
        screen.max_y() + resting.height,
        resting.width,
        resting.height,
    )
}

/// The listening panel's frame in a top-left, y-down convention (Hyprland's
/// own): `hud` mirrored. Its top sits `HUD_OFFSET_Y`'s magnitude *below*
/// the pointer, which in a y-down space is `+`, where `hud`'s y-up space
/// writes it `-`: the panel never covers what the pointer is aimed at.
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "the y-down rules are applied on Linux only")
)]
pub(crate) fn hud_top_left(pointer: (f64, f64), size: (f64, f64), visible: Rect) -> Rect {
    let (width, height) = size;
    let left = pointer.0 + HUD_OFFSET_X;
    let top = pointer.1 - HUD_OFFSET_Y;
    let x = left
        .max(visible.x + HUD_MARGIN)
        .min(visible.max_x() - width - HUD_MARGIN);
    let y = top
        .max(visible.y + HUD_MARGIN)
        .min(visible.max_y() - height - HUD_MARGIN);
    Rect::new(x, y, width, height)
}

/// A card's resting frame, top-left convention: centred horizontally,
/// `CARD_DROP` below the visible area's top edge — which is `visible.y`
/// here, not `visible.max_y()`.
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "the y-down rules are applied on Linux only")
)]
pub(crate) fn card_top_left(size: (f64, f64), visible: Rect) -> Rect {
    let (width, height) = size;
    let height = height.min(visible.height - CARD_DROP * 2.0).max(0.0);
    Rect::new(
        visible.x + (visible.width - width) / 2.0,
        visible.y + CARD_DROP,
        width,
        height,
    )
}

/// Where a card is when off screen, top-left convention: raised until it is
/// wholly above the screen's top edge, i.e. its bottom rests at `screen.y`.
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "the y-down rules are applied on Linux only")
)]
pub(crate) fn lifted_top_left(resting: Rect, screen: Rect) -> Rect {
    Rect::new(
        resting.x,
        screen.y - resting.height,
        resting.width,
        resting.height,
    )
}

/// A frame in the desktop's own convention — top-left origin at the primary
/// display's corner, y growing downward — in `AppKit`'s.
///
/// The one conversion into this file's convention, and it is here rather
/// than in `appkit.rs` so it is a test on any host. It exists because a
/// screen's place on the desktop arrives from the platform crate, which
/// speaks CoreGraphics, and a window is placed in `AppKit`'s points. The
/// flip is about the primary display's height, because that display's
/// corner is the origin of both.
pub(crate) fn from_desktop(
    (x, y, width, height): (f64, f64, f64, f64),
    primary_height: f64,
) -> Rect {
    Rect::new(x, primary_height - (y + height), width, height)
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "every value is a small whole number, exact in f64"
)]
mod tests {
    use super::*;

    /// A peek comes down whole: it starts at its resting size and column,
    /// hung from where its lip was, and so travels only downward.
    #[test]
    fn a_settling_peek_starts_whole_where_its_lip_was() {
        let lip = stopped((PEEK, PEEK), VISIBLE, Stop::Peek);
        let resting = card((808.0, 600.0), VISIBLE);
        let start = unfurled(lip, resting);
        assert_eq!(
            (start.x, start.width, start.height),
            (resting.x, 808.0, 600.0)
        );
        assert_eq!(start.y, lip.y, "its bottom edge is the lip's");
        assert!(
            start.max_y() > VISIBLE.max_y(),
            "it starts above the usable screen"
        );
        assert!(start.y > resting.y, "it travels down to rest");
    }

    /// A window wider than its panel takes the pointer over the panel's
    /// centred strip alone, above the shadow's room, and never more than
    /// the window.
    #[test]
    fn a_wide_window_takes_the_pointer_over_its_centred_strip_alone() {
        let frame = Rect::new(352.0, 306.0, 808.0, 600.0 + SHADOW_BELOW);
        let strip = within(frame, 396.0);
        assert_eq!(strip, Rect::new(558.0, 306.0 + SHADOW_BELOW, 396.0, 600.0));
        assert!(strip.contains((756.0, 600.0)), "the panel's middle");
        assert!(
            !strip.contains((400.0, 600.0)),
            "the clear ground beside it"
        );
        assert!(
            !strip.contains((756.0, 306.0 + SHADOW_BELOW / 2.0)),
            "the shadow under it"
        );
        assert_eq!(
            within(frame, 2000.0),
            Rect::new(352.0, 306.0 + SHADOW_BELOW, 808.0, 600.0)
        );
    }

    /// Given its window's size alone, a painted panel's input region is the
    /// centred strip `reach` wide from the window's top down to its shadow's
    /// room: the room beside and below the panel takes no click.
    #[test]
    fn a_painted_panels_input_region_leaves_its_shadow_room_out() {
        let (panel_w, panel_h) = (396.0, 600.0);
        let window = super::super::size::with_shadow((808.0, panel_h));
        let region = input_region(window, panel_w);
        assert_eq!(
            region,
            Rect::new((window.0 - panel_w) / 2.0, 0.0, panel_w, panel_h)
        );
        assert!(!region.contains((10.0, 10.0)), "the shadow beside it");
        assert!(
            !region.contains((window.0 / 2.0, window.1 - 1.0)),
            "the shadow under it"
        );
        assert_eq!(
            input_region(window, 2000.0),
            Rect::new(0.0, 0.0, window.0, panel_h),
            "never wider than the window"
        );
        assert_eq!(
            input_region((100.0, 40.0), 50.0),
            Rect::new(25.0, 0.0, 50.0, 0.0),
            "never taller than the window, and never negative"
        );
    }

    /// A 1512-wide screen whose menu bar takes the top 38 points: the
    /// visible frame the panel is clamped to.
    const VISIBLE: Rect = Rect::new(0.0, 0.0, 1512.0, 944.0);
    const SIZE: (f64, f64) = (200.0, 40.0);

    /// The primary display is the one both conventions agree on: its corner
    /// is the origin of each, one at the top and one at the bottom.
    #[test]
    fn the_primary_display_is_the_same_frame_in_both_conventions() {
        let frame = from_desktop((0.0, 0.0, 1512.0, 982.0), 982.0);
        assert_eq!(frame, Rect::new(0.0, 0.0, 1512.0, 982.0));
    }

    /// A display to the right, raised 200 points above the primary's top
    /// edge. The desktop measures its top edge down from the primary's top;
    /// `AppKit` measures its bottom edge up from the primary's bottom.
    #[test]
    fn a_second_display_is_flipped_about_the_primarys_height() {
        let frame = from_desktop((1512.0, -200.0, 1920.0, 1080.0), 982.0);
        assert_eq!(frame, Rect::new(1512.0, 102.0, 1920.0, 1080.0));
    }

    #[test]
    fn the_listening_panel_sits_below_and_right_of_the_pointer() {
        let frame = hud((500.0, 500.0), SIZE, VISIBLE);
        assert_eq!(frame.x, 514.0, "fourteen right of the pointer");
        assert_eq!(frame.max_y(), 476.0, "its top twenty-four below it");
    }

    #[test]
    fn the_listening_panel_is_held_wholly_on_the_pointers_screen() {
        let right = hud((1500.0, 500.0), SIZE, VISIBLE);
        assert_eq!(right.max_x(), 1512.0 - 8.0);

        let bottom = hud((500.0, 10.0), SIZE, VISIBLE);
        assert_eq!(bottom.y, 8.0);

        // On the menu bar: above the visible frame, held under it.
        let top = hud((500.0, 975.0), SIZE, VISIBLE);
        assert_eq!(top.max_y(), 944.0 - 8.0);

        let left = hud((-20.0, 500.0), SIZE, VISIBLE);
        assert_eq!(left.x, 8.0);
    }

    #[test]
    fn a_second_screen_clamps_to_its_own_edges() {
        let second = Rect::new(1512.0, -200.0, 1920.0, 1080.0);
        let frame = hud((1515.0, -190.0), SIZE, second);
        assert_eq!(frame.x, 1512.0 + 14.0 + 3.0, "right of the pointer");
        assert_eq!(frame.y, -200.0 + 8.0, "held above that screen's bottom");
    }

    #[test]
    fn growth_goes_downward_from_where_the_panel_appeared() {
        let short = hud((500.0, 500.0), (200.0, 40.0), VISIBLE);
        let tall = hud((500.0, 500.0), (200.0, 61.0), VISIBLE);
        assert_eq!(short.max_y(), tall.max_y(), "the heading moved");
        assert!(tall.y < short.y, "it grew upward");
    }

    #[test]
    fn a_pointer_on_the_top_edge_is_on_the_screen() {
        assert!(VISIBLE.contains((10.0, 944.0)));
        assert!(!VISIBLE.contains((10.0, 944.5)));
    }

    #[test]
    fn a_card_hangs_from_the_top_edge_of_the_pointers_screen_centred() {
        let frame = card((420.0, 200.0), VISIBLE);
        assert_eq!(frame.x + frame.width / 2.0, 756.0, "centred");
        assert_eq!(frame.max_y(), 944.0 - 8.0, "dropped eight below the top");
    }

    #[test]
    fn a_card_on_a_second_screen_is_centred_on_that_screen() {
        let second = Rect::new(1512.0, -200.0, 1920.0, 1080.0);
        let frame = card((320.0, 100.0), second);
        assert_eq!(frame.x, 1512.0 + 800.0);
        assert_eq!(frame.max_y(), 880.0 - 8.0);
    }

    #[test]
    fn a_card_taller_than_the_screen_is_held_on_it() {
        let frame = card((420.0, 5_000.0), VISIBLE);
        assert_eq!(frame.y, 8.0);
        assert_eq!(frame.max_y(), 944.0 - 8.0);
    }

    #[test]
    fn a_card_grows_downward_from_its_top_edge() {
        let short = card((420.0, 100.0), VISIBLE);
        let tall = card((420.0, 300.0), VISIBLE);
        assert_eq!(short.max_y(), tall.max_y());
    }

    /// A 1512-wide screen with a 185-wide notch and a 38-high menu bar.
    const FRAME: Rect = Rect::new(0.0, 0.0, 1512.0, 982.0);
    const SIDES: (Rect, Rect) = (
        Rect::new(0.0, 944.0, 663.5, 38.0),
        Rect::new(848.5, 944.0, 663.5, 38.0),
    );

    #[test]
    fn a_peek_hangs_whole_just_under_the_notch() {
        let peek = stopped((PEEK, PEEK), VISIBLE, Stop::Peek);
        assert_eq!(peek.max_y(), 944.0, "flush under the menu bar");
        assert_eq!(peek.y, 944.0 - PEEK, "all of it showing");
        assert_eq!(peek.x + peek.width / 2.0, 756.0, "centred on the notch");
        let rest = stopped((320.0, 300.0), VISIBLE, Stop::Rest);
        assert_eq!(rest, card((320.0, 300.0), VISIBLE));
    }

    #[test]
    fn the_notch_is_the_strip_between_the_top_areas_widened_to_the_panel() {
        let zone = notch(FRAME, VISIBLE, Some(SIDES), 320.0);
        assert_eq!(zone.x + zone.width / 2.0, 756.0, "centred on the notch");
        assert_eq!(zone.width, 320.0, "as wide as the panel it peeks");
        assert_eq!(zone.max_y(), 982.0, "up to the top edge");
        assert_eq!(zone.y, 944.0 - PEEK, "down over the peek's lip");
        let wide = notch(FRAME, VISIBLE, Some(SIDES), 100.0);
        assert_eq!(wide.width, 185.0, "never narrower than the notch");
    }

    #[test]
    fn a_screen_with_no_notch_has_a_strip_at_its_top_centre() {
        let zone = notch(FRAME, VISIBLE, None, 100.0);
        assert_eq!(zone.width, NOTCHLESS_WIDTH);
        assert_eq!(zone.x + zone.width / 2.0, 756.0);
        let hidden_menu_bar = notch(FRAME, FRAME, None, 100.0);
        assert_eq!(
            hidden_menu_bar.max_y() - hidden_menu_bar.y,
            NOTCH_REACH + PEEK
        );
    }

    #[test]
    fn a_peek_holds_against_a_wavering_pointer_but_not_a_departing_one() {
        let zone = notch(FRAME, VISIBLE, Some(SIDES), 320.0);
        let just_below = (756.0, zone.y - 8.0);
        assert!(!at_notch(just_below, zone, false), "not there yet");
        assert!(at_notch(just_below, zone, true), "wavering on the edge");
        assert!(!at_notch((756.0, 500.0), zone, true), "gone");
        assert!(at_notch((756.0, 982.0), zone, false), "at the very top");
    }

    #[test]
    fn a_lifted_card_is_wholly_above_the_screen() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let resting = card((420.0, 200.0), VISIBLE);
        let lifted = lifted(resting, screen);
        assert!(lifted.y >= screen.max_y(), "some of it is still on screen");
        assert_eq!(lifted.x, resting.x, "it moves straight up");
        assert_eq!(
            (lifted.width, lifted.height),
            (resting.width, resting.height)
        );
    }

    const TOP_LEFT_VISIBLE: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);

    #[test]
    fn top_left_the_listening_panel_sits_below_and_right_of_the_pointer() {
        let frame = hud_top_left((500.0, 500.0), SIZE, TOP_LEFT_VISIBLE);
        assert_eq!(frame.x, 514.0, "fourteen right of the pointer");
        assert_eq!(frame.y, 524.0, "its top twenty-four below it, growing down");
    }

    #[test]
    fn top_left_the_listening_panel_is_held_wholly_on_the_pointers_screen() {
        let right = hud_top_left((1910.0, 500.0), SIZE, TOP_LEFT_VISIBLE);
        assert_eq!(right.max_x(), 1920.0 - 8.0);

        let bottom = hud_top_left((500.0, 1070.0), SIZE, TOP_LEFT_VISIBLE);
        assert_eq!(bottom.max_y(), 1080.0 - 8.0);

        // Above the usable area, as a pointer over a bar is.
        let top = hud_top_left((500.0, -20.0), SIZE, TOP_LEFT_VISIBLE);
        assert_eq!(top.y, 8.0);

        let left = hud_top_left((-20.0, 500.0), SIZE, TOP_LEFT_VISIBLE);
        assert_eq!(left.x, 8.0);
    }

    #[test]
    fn top_left_a_card_hangs_from_the_top_edge_centred() {
        let frame = card_top_left((420.0, 200.0), TOP_LEFT_VISIBLE);
        assert_eq!(frame.x + frame.width / 2.0, 960.0, "centred");
        assert_eq!(frame.y, 8.0, "dropped eight below the top");
    }

    #[test]
    fn top_left_a_card_taller_than_the_screen_is_held_on_it() {
        let frame = card_top_left((420.0, 5_000.0), TOP_LEFT_VISIBLE);
        assert_eq!(frame.y, 8.0);
        assert_eq!(frame.max_y(), 1080.0 - 8.0);
    }

    #[test]
    fn top_left_a_lifted_card_is_wholly_above_the_screen() {
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let resting = card_top_left((420.0, 200.0), TOP_LEFT_VISIBLE);
        let lifted = lifted_top_left(resting, screen);
        assert!(
            lifted.y + lifted.height <= screen.y,
            "wholly above the top edge"
        );
        assert_eq!(lifted.x, resting.x, "it moves straight up");
    }
}
