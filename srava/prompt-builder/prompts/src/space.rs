//! Coordinate spaces.
//!
//! Two spaces are modelled and they are routinely confused, so a type
//! parameter separates them and no arithmetic crosses it
//! (`prompt-builder/docs/conventions.md`, Writing). Both origins are
//! top-left and every component is a whole unit, so converting between them
//! is a scale and a translation — never a flip.
//!
//! Conversions live here, beside the spaces, so that no adapter and no
//! surface re-derives one.
//!
//! What the type system catches is *mixing*, not *mislabelling*: an adapter
//! must be able to build a point, so `Point::new` will accept any pair of
//! numbers as any space. Arithmetic across spaces is a compile error;
//! stating a display coordinate in capture pixels is a convention nothing can
//! check, which is why conversion happens at one boundary and only there.

use core::fmt;
use core::marker::PhantomData;

mod sealed {
    pub trait Sealed {}
}

/// A coordinate space.
///
/// Sealed on purpose: these two are all there are. A platform's own
/// convention is a third, and it is resolved inside the adapter that speaks
/// it rather than modelled here.
pub trait Space: sealed::Sealed {}

/// Logical points, global across every display, origin top-left.
///
/// Uninhabited: it labels a space, and there is nothing to construct.
#[derive(Debug)]
pub enum DisplayPoints {}
impl sealed::Sealed for DisplayPoints {}
impl Space for DisplayPoints {}

/// Pixels of one specific capture, origin top-left.
#[derive(Debug)]
pub enum CapturePixels {}
impl sealed::Sealed for CapturePixels {}
impl Space for CapturePixels {}

/// A position in `S`.
pub struct Point<S: Space> {
    x: i32,
    y: i32,
    space: PhantomData<S>,
}

impl<S: Space> Point<S> {
    pub const fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            space: PhantomData,
        }
    }

    pub const fn x(self) -> i32 {
        self.x
    }

    pub const fn y(self) -> i32 {
        self.y
    }
}

/// An extent in `S`. Never negative, because a negative extent is not a thing
/// a capture or a display can have.
pub struct Size<S: Space> {
    width: u32,
    height: u32,
    space: PhantomData<S>,
}

impl<S: Space> Size<S> {
    pub const fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            space: PhantomData,
        }
    }

    pub const fn width(self) -> u32 {
        self.width
    }

    pub const fn height(self) -> u32 {
        self.height
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// A rectangle in `S`, half-open on its far edges.
pub struct Rect<S: Space> {
    origin: Point<S>,
    size: Size<S>,
}

impl<S: Space> Rect<S> {
    pub const fn new(origin: Point<S>, size: Size<S>) -> Self {
        Self { origin, size }
    }

    pub const fn origin(self) -> Point<S> {
        self.origin
    }

    pub const fn size(self) -> Size<S> {
        self.size
    }

    /// Half-open: a point lying on the far edge is outside.
    ///
    /// Computed in `i64` so that a rectangle reaching the far end of the
    /// coordinate range cannot overflow into containing nothing.
    pub fn contains(self, p: Point<S>) -> bool {
        let (x, y) = (i64::from(p.x()), i64::from(p.y()));
        let (min_x, min_y) = (i64::from(self.origin.x()), i64::from(self.origin.y()));
        let max_x = min_x + i64::from(self.size.width());
        let max_y = min_y + i64::from(self.size.height());
        x >= min_x && x < max_x && y >= min_y && y < max_y
    }

    /// A rectangle at the origin, covering an extent. The shape a capture's
    /// own bounds always take.
    pub const fn of_size(size: Size<S>) -> Self {
        Self::new(Point::new(0, 0), size)
    }
}

/// The conversion between a screen's place on the desktop and the pixels of
/// its own capture.
///
/// A capture is usually downscaled, so the two spaces differ by a scale as
/// well as an offset. Because both origins are top-left, that is all they
/// differ by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapping {
    frame: Rect<DisplayPoints>,
    size: Size<CapturePixels>,
}

impl Mapping {
    /// `None` when either extent has a zero dimension, which would make the
    /// scale undefined in one direction.
    pub const fn new(frame: Rect<DisplayPoints>, size: Size<CapturePixels>) -> Option<Self> {
        if frame.size().is_empty() || size.is_empty() {
            return None;
        }
        Some(Self { frame, size })
    }

    /// Every step is taken in `f64`, into which any `i32` converts exactly,
    /// so a display far from the origin cannot overflow the subtraction.
    pub fn to_capture(self, p: Point<DisplayPoints>) -> Point<CapturePixels> {
        let dx = f64::from(p.x()) - f64::from(self.frame.origin().x());
        let dy = f64::from(p.y()) - f64::from(self.frame.origin().y());
        let (sx, sy) = self.scale_to_capture();
        Point::new(floor_to_i32(dx * sx), floor_to_i32(dy * sy))
    }

    pub fn to_display(self, p: Point<CapturePixels>) -> Point<DisplayPoints> {
        let (sx, sy) = self.scale_to_capture();
        Point::new(
            floor_to_i32(f64::from(self.frame.origin().x()) + f64::from(p.x()) / sx),
            floor_to_i32(f64::from(self.frame.origin().y()) + f64::from(p.y()) / sy),
        )
    }

    fn scale_to_capture(self) -> (f64, f64) {
        (
            f64::from(self.size.width()) / f64::from(self.frame.size().width()),
            f64::from(self.size.height()) / f64::from(self.frame.size().height()),
        )
    }
}

/// Rounding is part of conversion and happens here, once, in one direction.
///
/// `floor` rather than truncation, because truncation rounds toward zero and
/// so would round the wrong way for a display to the left of the primary one.
// The saturating clamp is what makes the cast defined rather than merely
// unlikely.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to i32's range above"
)]
fn floor_to_i32(v: f64) -> i32 {
    let f = v.floor();
    if f <= f64::from(i32::MIN) {
        i32::MIN
    } else if f >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        f as i32
    }
}

// These could be derived. Derived impls would carry an `S: Clone` bound —
// and friends — which then propagates into the signature of every function
// generic over a space, for a parameter that exists only as a label.
macro_rules! space_impls {
    ($t:ident { $($field:ident),+ }) => {
        impl<S: Space> Clone for $t<S> {
            fn clone(&self) -> Self { *self }
        }
        impl<S: Space> Copy for $t<S> {}
        impl<S: Space> PartialEq for $t<S> {
            fn eq(&self, other: &Self) -> bool {
                $(self.$field == other.$field &&)+ true
            }
        }
        impl<S: Space> Eq for $t<S> {}
    };
}

/// `Debug` by field, for a type whose fields are never a person's own
/// position (`prompt-builder/docs/conventions.md`, Writing).
macro_rules! field_debug {
    ($t:ident { $($field:ident),+ }) => {
        impl<S: Space> fmt::Debug for $t<S> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($t))
                    $(.field(stringify!($field), &self.$field))+
                    .finish()
            }
        }
    };
}

space_impls!(Point { x, y });
space_impls!(Size { width, height });
space_impls!(Rect { origin, size });

field_debug!(Size { width, height });
field_debug!(Rect { origin, size });

/// Never where it is: a point is where a person pointed or drew, and that
/// never reaches a log (`prompt-builder/docs/conventions.md`, Writing).
impl<S: Space> fmt::Debug for Point<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Point(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen `scale` times larger than the capture taken of it, placed at
    /// `origin_x` along the desktop.
    fn mapping(origin_x: i32, scale: u32) -> Mapping {
        Mapping::new(
            Rect::new(
                Point::new(origin_x, 0),
                Size::new(1000 * scale, 500 * scale),
            ),
            Size::new(1000, 500),
        )
        .expect("neither extent is empty")
    }

    #[test]
    fn the_far_edge_is_outside() {
        let r: Rect<CapturePixels> = Rect::of_size(Size::new(100, 50));
        assert!(r.contains(Point::new(0, 0)));
        assert!(r.contains(Point::new(99, 49)));
        assert!(!r.contains(Point::new(100, 49)));
        assert!(!r.contains(Point::new(99, 50)));
    }

    #[test]
    fn a_screens_origin_is_its_captures_origin() {
        for origin_x in [-1920, 0, 1920] {
            let m = mapping(origin_x, 2);
            assert_eq!(m.to_capture(Point::new(origin_x, 0)), Point::new(0, 0));
        }
    }

    /// A display to the left of the primary one must not round the wrong
    /// way: `floor`, not truncation.
    #[test]
    fn a_display_left_of_the_origin_rounds_downwards() {
        let m = mapping(-1920, 2);
        assert_eq!(m.to_capture(Point::new(-1919, 0)).x(), 0);
        assert_eq!(m.to_capture(Point::new(-1918, 0)).x(), 1);
        assert_eq!(m.to_capture(Point::new(-1, 0)).x(), 959);
    }

    /// Converting back cannot recover what downscaling discarded, so the
    /// tolerance is the scale itself rather than a number that happens to fit.
    #[test]
    fn converting_back_lands_within_one_capture_pixel() {
        for scale in [1, 2, 4] {
            for origin_x in [-4000, 0, 4000] {
                let m = mapping(origin_x, scale);
                let inside = Point::new(origin_x + 500 * i32::try_from(scale).expect("small"), 250);
                let back = m.to_display(m.to_capture(inside));
                let slack = i32::try_from(scale).expect("small");
                assert!(
                    (back.x() - inside.x()).abs() <= slack,
                    "x drifted at scale {scale}: {back:?} from {inside:?}"
                );
                assert!(
                    (back.y() - inside.y()).abs() <= slack,
                    "y drifted at scale {scale}: {back:?} from {inside:?}"
                );
            }
        }
    }

    /// A frame at the far end of the coordinate range once overflowed the
    /// subtraction inside `to_capture`.
    #[test]
    fn a_frame_at_the_end_of_the_range_does_not_overflow() {
        let m = Mapping::new(
            Rect::new(Point::new(2_000_000_000, 0), Size::new(1000, 500)),
            Size::new(1000, 500),
        )
        .expect("neither extent is empty");
        assert_eq!(m.to_capture(Point::new(-2_000_000_000, 0)).x(), i32::MIN);
    }

    #[test]
    fn an_empty_extent_has_no_mapping() {
        assert!(Mapping::new(Rect::of_size(Size::new(0, 1000)), Size::new(1000, 500)).is_none());
    }

    /// A point is where a person pointed or drew; its `Debug` says so and
    /// nothing more (`prompt-builder/docs/conventions.md`, Writing).
    #[test]
    fn a_point_debugs_without_where_it_is() {
        let p: Point<CapturePixels> = Point::new(1234, 5678);
        let printed = format!("{p:?}");
        assert!(
            !printed.contains("1234") && !printed.contains("5678"),
            "{printed}"
        );
    }
}
