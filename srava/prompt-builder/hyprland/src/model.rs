//! Hyprland's own JSON (`hyprctl -j monitors|cursorpos|activewindow`) into
//! Prompt Builder's types. Pure, so every rule here is a test on any host —
//! `ipc.rs` is the only thing that touches a process.
//!
//! No coordinate flip: Hyprland reports monitor and window geometry
//! top-left, y-down, global across every output — the same convention
//! `DisplayPoints` already is.

use std::sync::Arc;

use serde::Deserialize;
use srava_prompt_builder::{
    DisplayPoints, Image, Instant, NonEmpty, Point, Rect, Referent, Region, Screen, ScreenId, Size,
    Snapshot, Window,
};

/// One monitor, as `hyprctl -j monitors` reports it.
#[derive(Debug, Deserialize)]
pub struct Monitor {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub focused: bool,
    /// What bars and panels hold back from each edge, as Hyprland reports
    /// it: `[left, top, right, bottom]`, in logical pixels. Absent from
    /// older JSON, so it defaults to nothing held back.
    #[serde(default)]
    pub reserved: [i32; 4],
    /// How the output is turned, as Wayland numbers it: an odd value is a
    /// quarter turn, which `width` and `height` do not include.
    #[serde(default)]
    pub transform: i32,
}

impl Monitor {
    /// Its width and height in logical pixels, the space its place, the
    /// pointer and every window are in, turned as the output is.
    /// `hyprctl monitors` reports the size alone in physical pixels, before
    /// any turn; a scale of 0 or less is read as 1.
    pub fn logical_size(&self) -> (f64, f64) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        let (width, height) = if self.transform % 2 == 1 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        (f64::from(width) / scale, f64::from(height) / scale)
    }

    /// Its logical extent, rounded to whole points.
    fn logical_frame(&self) -> Rect<DisplayPoints> {
        let (width, height) = self.logical_size();
        Rect::new(
            Point::new(self.x, self.y),
            Size::new(whole(width), whole(height)),
        )
    }
}

/// A logical length as whole points; never negative.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=u32::MAX before the cast"
)]
fn whole(length: f64) -> u32 {
    length.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// One bind, as `hyprctl -j binds` reports it. Only the fields that tell
/// srava's own binds from a person's; the rest of the JSON is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Bind {
    pub modmask: u32,
    pub key: String,
    pub catch_all: bool,
    pub submap: String,
    pub dispatcher: String,
    pub arg: String,
}

/// `hyprctl -j cursorpos`.
#[derive(Deserialize, Clone, Copy)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
}

/// Never where it was: the pointer is where a person pointed
/// (`prompt-builder/macos/src/model.rs`'s `MacPointer`, mirrored).
impl std::fmt::Debug for CursorPos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CursorPos(..)")
    }
}

/// `hyprctl -j activewindow`. Only the fields the conversion uses; the rest
/// of the JSON is ignored by `serde`, not an error.
#[derive(Deserialize)]
pub struct ActiveWindow {
    pub class: String,
    pub title: String,
    pub at: (i32, i32),
    pub size: (i32, i32),
}

impl std::fmt::Debug for ActiveWindow {
    /// The title's length, never the title, as `MacWindow`'s; its position
    /// (`at`) never either, as `MacWindow` omits `x, y`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveWindow")
            .field("class", &self.class)
            .field(
                "title",
                &format_args!("{} chars", self.title.chars().count()),
            )
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// The monitors ordered with the one under `cursor` first. `None` when the
/// pointer is on no monitor (mid-reconfiguration) — reported, not guessed,
/// the same rule `srava-macos`'s `layout()` follows.
pub(crate) fn ordered_by_pointer(monitors: &[Monitor], cursor: CursorPos) -> Option<Vec<&Monitor>> {
    let under = monitors
        .iter()
        .position(|m| m.logical_frame().contains(Point::new(cursor.x, cursor.y)))?;
    let mut ordered: Vec<&Monitor> = Vec::with_capacity(monitors.len());
    ordered.push(&monitors[under]);
    ordered.extend(
        monitors
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != under)
            .map(|(_, m)| m),
    );
    Some(ordered)
}

/// Builds a `Snapshot` from Hyprland's own facts and the images already
/// captured for each monitor, in the same order `ordered_by_pointer` put
/// them in. `images` must have one entry per monitor in `monitors`, in
/// that same order — `capture.rs` is what keeps that true; this function
/// does not reorder anything itself; call it with `monitors` already
/// ordered by `ordered_by_pointer`.
///
/// Floors and clamps the pointer into the first screen's image, the same
/// rule `Snapshot::new` already enforces (`prompt-builder/docs/design.md`
/// §2, Inside the capture) — this function just supplies the arithmetic to
/// get there; `Snapshot::new` is still what refuses an out-of-bounds
/// pointer.
pub fn to_snapshot(
    monitors_by_pointer: &[&Monitor],
    cursor: CursorPos,
    active: Option<&ActiveWindow>,
    images: Vec<Image>,
    at: Instant,
) -> Option<Snapshot> {
    const REFERENT_RADIUS: i32 = 96;

    let screens: Vec<Screen> = monitors_by_pointer
        .iter()
        .zip(images)
        .map(|(m, image)| Screen {
            id: ScreenId::new(m.name.clone()),
            frame: m.logical_frame(),
            image: Arc::new(image),
        })
        .collect();
    let screens = NonEmpty::from_vec(screens)?;

    let mapping = screens.first().mapping()?;
    let pointer_display = Point::<DisplayPoints>::new(cursor.x, cursor.y);
    let pointer = mapping.to_capture(pointer_display);

    let window = active.map(|w| Window {
        app_id: w.class.clone(),
        title: w.title.clone(),
        frame: Rect::new(
            Point::new(w.at.0, w.at.1),
            Size::new(
                w.size.0.max(0).cast_unsigned(),
                w.size.1.max(0).cast_unsigned(),
            ),
        ),
    });

    let under = {
        let region: Region = Rect::new(
            Point::new(pointer.x() - REFERENT_RADIUS, pointer.y() - REFERENT_RADIUS),
            Size::new(
                (REFERENT_RADIUS * 2).cast_unsigned(),
                (REFERENT_RADIUS * 2).cast_unsigned(),
            ),
        );
        Some(Referent::Region(clamp_into(
            region,
            screens.first().image.bounds(),
        )))
    };

    Snapshot::new(at, screens, pointer, window, under)
}

/// Clamps `region` into `bounds`, shrinking from whichever edges overhang.
fn clamp_into(region: Region, bounds: Region) -> Region {
    let (bx0, by0) = (bounds.origin().x(), bounds.origin().y());
    let (bx1, by1) = (
        bx0 + bounds.size().width().cast_signed(),
        by0 + bounds.size().height().cast_signed(),
    );
    let x0 = region.origin().x().max(bx0);
    let y0 = region.origin().y().max(by0);
    let x1 = (region.origin().x() + region.size().width().cast_signed()).min(bx1);
    let y1 = (region.origin().y() + region.size().height().cast_signed()).min(by1);
    Rect::new(
        Point::new(x0, y0),
        Size::new(
            (x1 - x0).max(0).cast_unsigned(),
            (y1 - y0).max(0).cast_unsigned(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This host's own two 1920×1080 outputs side by side, scale 1 — a real
    /// fixture, not invented.
    fn two_outputs() -> Vec<Monitor> {
        vec![
            Monitor {
                name: "HDMI-A-1".into(),
                width: 1920,
                height: 1080,
                x: 0,
                y: 0,
                scale: 1.0,
                focused: false,
                reserved: [0; 4],
                transform: 0,
            },
            Monitor {
                name: "DP-3".into(),
                width: 1920,
                height: 1080,
                x: 1920,
                y: 0,
                scale: 1.0,
                focused: true,
                reserved: [0; 4],
                transform: 0,
            },
        ]
    }

    #[test]
    fn the_pointers_monitor_comes_first() {
        let monitors = two_outputs();
        let ordered =
            ordered_by_pointer(&monitors, CursorPos { x: 2462, y: 489 }).expect("on a monitor");
        assert_eq!(ordered[0].name, "DP-3");
        assert_eq!(ordered[1].name, "HDMI-A-1");
    }

    #[test]
    fn a_pointer_on_neither_monitor_is_reported_not_guessed() {
        let monitors = two_outputs();
        assert!(ordered_by_pointer(&monitors, CursorPos { x: -50, y: 0 }).is_none());
    }

    /// A synthetic mismatched-scale, offset layout — not this host's, to
    /// exercise the general case.
    #[test]
    fn a_second_monitor_offset_and_differently_scaled_orders_correctly() {
        let monitors = vec![
            Monitor {
                name: "A".into(),
                width: 2560,
                height: 1440,
                x: 0,
                y: 0,
                scale: 1.25,
                focused: false,
                reserved: [0; 4],
                transform: 0,
            },
            Monitor {
                name: "B".into(),
                width: 1920,
                height: 1080,
                x: 2560,
                y: -200,
                scale: 1.0,
                focused: true,
                reserved: [0; 4],
                transform: 0,
            },
        ];
        let ordered = ordered_by_pointer(&monitors, CursorPos { x: 2600, y: -100 }).expect("on B");
        assert_eq!(ordered[0].name, "B");
        assert_eq!(ordered[1].name, "A");
    }

    #[test]
    fn monitors_json_parses() {
        let json = r#"[{"name":"HDMI-A-1","width":1920,"height":1080,"x":0,"y":0,"scale":1,"focused":true}]"#;
        let monitors: Vec<Monitor> = serde_json::from_str(json).expect("valid");
        assert_eq!(monitors[0].name, "HDMI-A-1");
    }

    #[test]
    fn activewindow_json_with_extra_fields_still_parses() {
        // A real capture from this host, trimmed — `serde` ignores fields
        // this type does not name, which is what lets Hyprland add fields
        // to `activewindow` without breaking this parse.
        let json = r#"{"address":"0x1","mapped":true,"class":"Alacritty",
            "title":"a shell","at":[1932,38],"size":[1896,1030],"pid":1}"#;
        let w: ActiveWindow = serde_json::from_str(json).expect("valid");
        assert_eq!(w.class, "Alacritty");
        assert_eq!(w.at, (1932, 38));
    }

    #[test]
    fn a_referent_near_an_edge_is_clamped_into_the_capture() {
        let bounds: Region = Rect::of_size(Size::new(1920, 1080));
        let region: Region = Rect::new(Point::new(-50, -50), Size::new(192, 192));
        let clamped = clamp_into(region, bounds);
        assert_eq!(clamped.origin(), Point::new(0, 0));
    }

    fn image(width: u32, height: u32) -> Image {
        Image {
            bytes: Vec::new(),
            mime: srava_prompt_builder::MediaType::new("image/png"),
            size: Size::new(width, height),
        }
    }

    /// A monitor at scale 2: 3840×2160 physical, 1920×1080 logical, placed
    /// at logical (1920, 0) — right of a 1920-wide one.
    fn scaled() -> Monitor {
        Monitor {
            name: "eDP-1".into(),
            width: 3840,
            height: 2160,
            x: 1920,
            y: 0,
            scale: 2.0,
            focused: true,
            reserved: [0; 4],
            transform: 0,
        }
    }

    #[test]
    fn a_scaled_monitor_holds_only_the_pointers_within_its_logical_extent() {
        let monitors = vec![scaled()];
        assert!(ordered_by_pointer(&monitors, CursorPos { x: 3839, y: 1079 }).is_some());
        assert!(
            ordered_by_pointer(&monitors, CursorPos { x: 3840, y: 500 }).is_none(),
            "past its logical right edge, though inside its physical width"
        );
    }

    #[test]
    fn at_scale_one_a_pointer_lands_on_the_same_pixel_of_its_capture() {
        let monitors = two_outputs();
        let ordered =
            ordered_by_pointer(&monitors, CursorPos { x: 2462, y: 489 }).expect("on DP-3");
        let snapshot = to_snapshot(
            &ordered,
            CursorPos { x: 2462, y: 489 },
            None,
            vec![image(1920, 1080), image(1920, 1080)],
            Instant::from_millis(0),
        )
        .expect("a snapshot");
        assert_eq!(
            snapshot.pointer_screen().frame.size(),
            Size::new(1920, 1080)
        );
        assert_eq!(snapshot.pointer(), Point::new(542, 489));
    }

    #[test]
    fn at_scale_two_a_pointer_lands_on_twice_its_logical_offset() {
        let monitors = vec![scaled()];
        let ordered = ordered_by_pointer(&monitors, CursorPos { x: 2020, y: 50 }).expect("on it");
        let snapshot = to_snapshot(
            &ordered,
            CursorPos { x: 2020, y: 50 },
            None,
            vec![image(3840, 2160)],
            Instant::from_millis(0),
        )
        .expect("a snapshot");
        assert_eq!(
            snapshot.pointer_screen().frame.size(),
            Size::new(1920, 1080)
        );
        assert_eq!(snapshot.pointer(), Point::new(200, 100));
    }

    #[test]
    fn a_monitor_turned_a_quarter_is_as_tall_as_it_is_wide_unturned() {
        let turned = Monitor {
            transform: 1,
            ..scaled()
        };
        assert_eq!(turned.logical_size(), (1080.0, 1920.0));
        assert_eq!(
            Monitor {
                transform: 2,
                ..scaled()
            }
            .logical_size(),
            (1920.0, 1080.0)
        );
    }
}
