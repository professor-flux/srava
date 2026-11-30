//! What the helper reports, and how it becomes the domain.
//!
//! Pure: nothing here runs a process, reads a clock or touches a screen. The
//! platform's own conventions are resolved exactly once, here, so nothing
//! downstream ever sees them (`prompt-builder/docs/conventions.md`, Writing).
//!
//! **There is no vertical flip on macOS, and that is worth saying plainly.**
//! CoreGraphics reports a top-left origin over the whole desktop, in points,
//! and `DisplayPoints` is top-left too. So the conversion is a floor and
//! a bounds check — no flip, no scale division. A display's Retina factor
//! survives only as the ratio between `Screen.frame` and `Image.size`,
//! which `Mapping` already resolves.
//!
//! A wrong flip is the failure to fear: a mirrored point lands on the
//! screen, moves when the pointer moves, is exactly correct at the middle and
//! wrong everywhere else. Not needing one at all is the reason to say so —
//! a reader who half-remembers `AppKit`'s bottom-left origin will come looking
//! for a flip, and its absence is deliberate rather than forgotten. `AppKit` is
//! bottom-left; `CoreGraphics` is not, and the helper reports `CoreGraphics`.

use serde::Deserialize;
use srava_prompt_builder::{
    CapturePixels, DisplayPoints, Image, MediaType, Point, Rect, Screen, ScreenId, Size, Window,
};

/// One display, as CoreGraphics reports it: top-left origin, points.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MacDisplay {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl MacDisplay {
    /// Half-open, like every rectangle here: a point on the far edge belongs
    /// to the next display, not to this one.
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    fn frame(&self) -> Rect<DisplayPoints> {
        Rect::new(
            Point::new(floor(self.x), floor(self.y)),
            Size::new(floor_u32(self.w), floor_u32(self.h)),
        )
    }
}

/// The pointer, fractional, exactly as `CGEvent` gives it.
///
/// `532.46875` was observed on a real machine. It is floored rather than
/// rounded, because rounding sends a pointer near a far edge one unit past it
/// — and `Snapshot::new` then refuses the whole capture, intermittently and
/// depending on where the pointer happened to be
/// (`prompt-builder/docs/design.md` §2, Inside the capture).
#[derive(Copy, Clone, Deserialize, PartialEq)]
pub struct MacPointer {
    pub x: f64,
    pub y: f64,
}

/// Never where it was: the pointer is where a person pointed.
impl std::fmt::Debug for MacPointer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MacPointer(..)")
    }
}

/// The frontmost ordinary window, from `CGWindowListCopyWindowInfo`.
#[derive(Clone, Deserialize, PartialEq)]
pub struct MacWindow {
    pub owner: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl std::fmt::Debug for MacWindow {
    /// The title's length, never the title, as `Window`'s; its position never
    /// either, as `Point`'s.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacWindow")
            .field("owner", &self.owner)
            .field(
                "title",
                &format_args!("{} chars", self.title.chars().count()),
            )
            .field("w", &self.w)
            .field("h", &self.h)
            .finish_non_exhaustive()
    }
}

/// Everything `srava-helper geometry` prints, in one object so that the
/// pointer, the displays and the window all describe one instant
/// (`prompt-builder/docs/design.md` §2, One moment).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    /// `CGPreflightScreenCaptureAccess`, which is ungated and never prompts.
    /// False means a capture would be refused, and the adapter says so
    /// without attempting one.
    pub screen_recording: bool,
    pub pointer: MacPointer,
    pub displays: Vec<MacDisplay>,
    pub active: Option<MacWindow>,
}

/// One display to capture, paired with the screen it will become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub screen: ScreenId,
    /// The `CGDirectDisplayID`, for `srava-helper capture <id> <max>`.
    pub display_id: u32,
}

/// The desktop, converted and ordered.
///
/// Separated from the capture so that the whole coordinate conversion is
/// testable with no screen present: the process side asks the helper, calls
/// this, captures each output, and hands the bytes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The pointer in desktop points. It becomes `CapturePixels` only once
    /// its screen's capture size is known, because that is the conversion
    /// `Mapping` performs and this type has no business duplicating it.
    pub pointer: Point<DisplayPoints>,
    pub pointer_screen: ScreenId,
    /// Every display, the pointer's first.
    pub frames: Vec<(ScreenId, Rect<DisplayPoints>)>,
    /// Every display, in the same order as `frames`.
    pub outputs: Vec<Output>,
}

impl Layout {
    /// The frontmost window, converted against the same desktop as everything
    /// else in this snapshot.
    pub fn window(&self, window: &MacWindow) -> Window {
        Window {
            app_id: window.owner.clone(),
            title: window.title.clone(),
            frame: Rect::new(
                Point::new(floor(window.x), floor(window.y)),
                Size::new(floor_u32(window.w), floor_u32(window.h)),
            ),
        }
    }

    /// A screen, once its picture exists.
    ///
    /// The picture's size and the frame together are what `Mapping` needs, so
    /// this is where the two halves of one display meet.
    pub fn screen(&self, index: usize, image: Image) -> Option<Screen> {
        let (id, frame) = self.frames.get(index)?;
        Some(Screen {
            id: id.clone(),
            frame: *frame,
            image: std::sync::Arc::new(image),
        })
    }
}

/// Why a layout could not be built.
///
/// Both are momentary states a machine really reaches while displays are
/// being reconfigured, so they are reported rather than treated as
/// impossible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// The helper reported no displays at all.
    NoDisplays,
    /// The pointer lies on no display. Briefly true mid-reconfiguration.
    PointerOnNoDisplay,
}

/// Builds the desktop from what the helper reported.
///
/// The pointer's screen comes first, which is what makes "the screen a person
/// was looking at" a position in a list rather than a flag on one of them.
///
/// # Errors
///
/// [`LayoutError::NoDisplays`] when the helper reported none, and
/// [`LayoutError::PointerOnNoDisplay`] when the pointer lies on none of them
/// — both momentary states a machine reaches while displays are being
/// reconfigured, so both are reported rather than guessed past.
pub fn layout(pointer: MacPointer, displays: &[MacDisplay]) -> Result<Layout, LayoutError> {
    if displays.is_empty() {
        return Err(LayoutError::NoDisplays);
    }

    let found = displays
        .iter()
        .position(|d| d.contains(pointer.x, pointer.y))
        .ok_or(LayoutError::PointerOnNoDisplay)?;

    // The pointer's display first, then the rest in the order CoreGraphics
    // gave them. Stable, so two captures of an unchanged desktop agree.
    let ordered: Vec<&MacDisplay> = std::iter::once(&displays[found])
        .chain(
            displays
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != found)
                .map(|(_, d)| d),
        )
        .collect();

    let frames = ordered
        .iter()
        .map(|d| (ScreenId::new(d.id.to_string()), d.frame()))
        .collect();
    let outputs = ordered
        .iter()
        .map(|d| Output {
            screen: ScreenId::new(d.id.to_string()),
            display_id: d.id,
        })
        .collect();

    Ok(Layout {
        pointer: Point::new(floor(pointer.x), floor(pointer.y)),
        pointer_screen: ScreenId::new(ordered[0].id.to_string()),
        frames,
        outputs,
    })
}

/// A region of the capture around the pointer, for a referent nothing named.
///
/// Clamped into the capture, because the pointer may be near an edge and a
/// referent that stuck out would describe pixels the capture does not hold.
pub fn region_around(
    pointer: Point<CapturePixels>,
    bounds: Rect<CapturePixels>,
    radius: i32,
) -> Rect<CapturePixels> {
    let min_x = pointer.x().saturating_sub(radius).max(bounds.origin().x());
    let min_y = pointer.y().saturating_sub(radius).max(bounds.origin().y());
    let far_x = i64::from(bounds.origin().x()) + i64::from(bounds.size().width());
    let far_y = i64::from(bounds.origin().y()) + i64::from(bounds.size().height());
    let max_x = i64::from(pointer.x().saturating_add(radius)).min(far_x);
    let max_y = i64::from(pointer.y().saturating_add(radius)).min(far_y);

    let w = u32::try_from((max_x - i64::from(min_x)).max(0)).unwrap_or(0);
    let h = u32::try_from((max_y - i64::from(min_y)).max(0)).unwrap_or(0);
    Rect::new(Point::new(min_x, min_y), Size::new(w, h))
}

/// A picture the helper produced, once its size is read from the PNG.
pub fn image(bytes: Vec<u8>, size: Size<CapturePixels>) -> Image {
    Image {
        bytes,
        // The helper encodes PNG and nothing else, so this is a statement of
        // what it produced rather than a choice made here.
        mime: MediaType::new("image/png"),
        size,
    }
}

/// Floor, never round or truncate.
///
/// Truncation rounds toward zero, so a display left of the primary one would
/// round the wrong way — the same argument `Mapping` makes, applied at the
/// platform's own edge.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped into i32's range first"
)]
fn floor(v: f64) -> i32 {
    let f = v.floor();
    if f <= f64::from(i32::MIN) {
        i32::MIN
    } else if f >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        f as i32
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped into u32's range first"
)]
fn floor_u32(v: f64) -> u32 {
    let f = v.floor();
    if f <= 0.0 {
        0
    } else if f >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        f as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_debugs_without_where_it_was() {
        let pointer = MacPointer {
            x: 532.468_75,
            y: 917.0,
        };
        let window = MacWindow {
            owner: "app".into(),
            title: String::new(),
            x: 311.0,
            y: 422.0,
            w: 800.0,
            h: 600.0,
        };
        for printed in [format!("{pointer:?}"), format!("{window:?}")] {
            for n in ["532", "917", "311", "422"] {
                assert!(!printed.contains(n), "{printed}");
            }
        }
    }

    #[test]
    fn a_window_debugs_without_its_title() {
        let window = MacWindow {
            owner: "Mail".to_owned(),
            title: "Re: the diagnosis".to_owned(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        let printed = format!("{window:?}");
        assert!(!printed.contains("diagnosis"), "{printed}");
    }

    fn display(id: u32, x: f64, y: f64, w: f64, h: f64) -> MacDisplay {
        MacDisplay { id, x, y, w, h }
    }

    /// A laptop with an external display to its left, which is the layout
    /// that catches a sign error.
    fn two_displays() -> Vec<MacDisplay> {
        vec![
            display(1, 0.0, 0.0, 1512.0, 982.0),
            display(2, -1920.0, 0.0, 1920.0, 1080.0),
        ]
    }

    #[test]
    fn the_pointers_display_comes_first() {
        let layout = layout(
            MacPointer {
                x: -900.0,
                y: 500.0,
            },
            &two_displays(),
        )
        .expect("the pointer is on the left-hand display");

        assert_eq!(layout.pointer_screen, ScreenId::new("2"));
        assert_eq!(layout.outputs[0].display_id, 2);
        assert_eq!(layout.outputs[1].display_id, 1);
    }

    #[test]
    fn every_display_is_carried_even_when_the_pointer_is_on_one() {
        let layout =
            layout(MacPointer { x: 10.0, y: 10.0 }, &two_displays()).expect("the pointer is home");
        assert_eq!(layout.outputs.len(), 2);
        assert_eq!(layout.frames.len(), 2);
    }

    /// The pointer is floored, never rounded, so it stays inside its capture.
    /// `532.46875` is a real observed value.
    #[test]
    fn in_capture_a_fractional_pointer_is_floored_rather_than_rounded() {
        let layout = layout(
            MacPointer {
                x: 532.468_75,
                y: 981.9,
            },
            &two_displays(),
        )
        .expect("on the laptop display");

        assert_eq!(layout.pointer, Point::new(532, 981));
    }

    /// Rounding would put this pointer at y=982, one past the display's own
    /// last row, and `Snapshot::new` would refuse the capture.
    #[test]
    fn in_capture_a_pointer_against_a_far_edge_stays_on_its_display() {
        let displays = two_displays();
        let layout = layout(
            MacPointer {
                x: 1511.6,
                y: 981.6,
            },
            &displays,
        )
        .expect("still on the display");

        let (_, frame) = &layout.frames[0];
        assert!(
            frame.contains(layout.pointer),
            "{:?} left its own display {frame:?}",
            layout.pointer
        );
    }

    /// A display to the left of the origin has negative coordinates, and
    /// truncation rounds toward zero — which would move a point rightwards
    /// there and nowhere else.
    #[test]
    fn in_capture_a_display_left_of_the_origin_floors_downwards() {
        let layout = layout(MacPointer { x: -0.5, y: 10.0 }, &two_displays())
            .expect("on the left-hand display");
        assert_eq!(layout.pointer.x(), -1);
    }

    #[test]
    fn a_pointer_on_no_display_is_reported_rather_than_guessed() {
        assert_eq!(
            layout(
                MacPointer {
                    x: 9000.0,
                    y: 9000.0
                },
                &two_displays()
            ),
            Err(LayoutError::PointerOnNoDisplay)
        );
    }

    #[test]
    fn no_displays_is_reported_rather_than_guessed() {
        assert_eq!(
            layout(MacPointer { x: 0.0, y: 0.0 }, &[]),
            Err(LayoutError::NoDisplays)
        );
    }

    /// The far edge belongs to the next display. Without this a pointer on a
    /// shared boundary would be attributed to whichever display was listed
    /// first, which is not stable across reconfigurations.
    #[test]
    fn in_capture_a_displays_far_edge_belongs_to_its_neighbour() {
        let displays = vec![
            display(1, 0.0, 0.0, 100.0, 100.0),
            display(2, 100.0, 0.0, 100.0, 100.0),
        ];
        let layout = layout(MacPointer { x: 100.0, y: 10.0 }, &displays).expect("on the second");
        assert_eq!(layout.pointer_screen, ScreenId::new("2"));
    }

    #[test]
    fn in_capture_a_window_keeps_the_desktops_own_coordinates() {
        let layout =
            layout(MacPointer { x: 10.0, y: 10.0 }, &two_displays()).expect("the pointer is home");
        let window = layout.window(&MacWindow {
            owner: "Finder".into(),
            title: "Downloads".into(),
            x: 40.9,
            y: 60.9,
            w: 800.9,
            h: 600.9,
        });

        assert_eq!(window.frame.origin(), Point::new(40, 60));
        assert_eq!(window.frame.size(), Size::new(800, 600));
        assert_eq!(window.app_id, "Finder");
    }

    #[test]
    fn in_capture_a_referent_stays_inside_the_capture() {
        let bounds: Rect<CapturePixels> = Rect::of_size(Size::new(1280, 800));

        for pointer in [
            Point::new(0, 0),
            Point::new(1279, 799),
            Point::new(640, 400),
            Point::new(5, 795),
        ] {
            let region = region_around(pointer, bounds, 96);
            let far = Point::new(
                region.origin().x() + i32::try_from(region.size().width()).expect("small") - 1,
                region.origin().y() + i32::try_from(region.size().height()).expect("small") - 1,
            );
            assert!(
                bounds.contains(region.origin()),
                "{pointer:?} origin escaped"
            );
            assert!(bounds.contains(far), "{pointer:?} far corner escaped");
        }
    }

    /// The helper's own JSON, parsed as it is actually printed. A field
    /// renamed on one side and not the other is a failure this catches and
    /// nothing else would.
    #[test]
    fn the_helpers_geometry_parses_as_it_is_printed() {
        let raw = r#"{
            "screenRecording": true,
            "pointer": {"x": 532.46875, "y": 300.5},
            "displays": [{"id": 1, "x": 0, "y": 0, "w": 1512, "h": 982}],
            "active": {"owner":"Finder","title":"Downloads",
                       "x":40,"y":60,"w":800,"h":600}
        }"#;

        let geometry: Geometry = serde_json::from_str(raw).expect("the helper's own shape");
        assert!(geometry.screen_recording);
        assert_eq!(geometry.displays.len(), 1);
        assert_eq!(geometry.active.expect("a window").owner, "Finder");
    }

    /// `active` is best-effort: without an accessibility grant the title is
    /// often empty, and there may be no frontmost window at all.
    #[test]
    fn geometry_parses_with_no_frontmost_window() {
        let raw = r#"{
            "screenRecording": false,
            "pointer": {"x": 0, "y": 0},
            "displays": [{"id": 1, "x": 0, "y": 0, "w": 100, "h": 100}],
            "active": null
        }"#;

        let geometry: Geometry =
            serde_json::from_str(raw).expect("a desktop with nothing in front");
        assert!(!geometry.screen_recording);
        assert!(geometry.active.is_none());
    }
}
