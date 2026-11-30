//! The overlay's pure rules: a drawn point placed on the sheet, and which
//! points of a drawing are yet to be sent.

use core::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

/// One position the pointer was watched at, in the screen's own points.
///
/// Fractional, as a watched pointer reports it.
#[derive(Clone, Copy, Serialize, Deserialize, Type)]
pub(crate) struct Position {
    #[specta(type = specta_typescript::Number)]
    pub(crate) x: f64,
    #[specta(type = specta_typescript::Number)]
    pub(crate) y: f64,
}

/// Where the pointer went, never printed.
impl fmt::Debug for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Position(..)")
    }
}

/// A point of the drawing, in the picture's pixels, as the page covering the
/// screen draws it: in that screen's own points, from its own corner.
pub(crate) fn drawn_on_sheet(
    frame: srava_prompt_builder::Rect<srava_prompt_builder::DisplayPoints>,
    image: srava_prompt_builder::Size<srava_prompt_builder::CapturePixels>,
    at: srava_prompt_builder::Point<srava_prompt_builder::CapturePixels>,
) -> Position {
    let scale = |length: u32, of: u32| {
        if of == 0 {
            0.0
        } else {
            f64::from(length) / f64::from(of)
        }
    };
    Position {
        x: f64::from(at.x()) * scale(frame.size().width(), image.width()),
        y: f64::from(at.y()) * scale(frame.size().height(), image.height()),
    }
}

/// One thing the page draws: a point joined to the one before, or the pen
/// lifted, so the next point starts a new line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    Lift,
    Point(srava_prompt_builder::Point<srava_prompt_builder::CapturePixels>),
}

/// Where the pointer went, never printed.
impl fmt::Debug for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lift => f.write_str("Lift"),
            Self::Point(_) => f.write_str("Point(..)"),
        }
    }
}

/// What the page has not drawn of `strokes`, past the first `sent` points:
/// each point in order, and the pen lifted before the first point of every
/// stroke after the first, so the trail is drawn as the strokes are. A
/// drawing only grows, so what the page was told stays true.
pub(crate) fn unsent(strokes: &[srava_prompt_builder::Stroke], sent: usize) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut seen = 0;
    for (index, stroke) in strokes.iter().enumerate() {
        for (at_start, point) in stroke.points().iter().enumerate() {
            if seen >= sent {
                if index > 0 && at_start == 0 {
                    marks.push(Mark::Lift);
                }
                marks.push(Mark::Point(*point));
            }
            seen += 1;
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(points: &[(i32, i32)]) -> srava_prompt_builder::Stroke {
        let points: Vec<_> = points
            .iter()
            .map(|&(x, y)| srava_prompt_builder::Point::new(x, y))
            .collect();
        srava_prompt_builder::Stroke::new(
            srava_prompt_builder::NonEmpty::from_vec(points).expect("a point"),
        )
    }

    /// A pixel of a half-size picture is two of the screen's points, from
    /// the sheet's own corner wherever the screen sits on the desktop.
    #[test]
    fn a_drawn_pixel_is_drawn_at_its_place_on_the_sheet() {
        let frame = srava_prompt_builder::Rect::new(
            srava_prompt_builder::Point::new(1512, -200),
            srava_prompt_builder::Size::new(1920, 1080),
        );
        let told = drawn_on_sheet(
            frame,
            srava_prompt_builder::Size::new(960, 540),
            srava_prompt_builder::Point::new(50, 25),
        );
        assert!((told.x - 100.0).abs() < f64::EPSILON, "{told:?}");
        assert!((told.y - 50.0).abs() < f64::EPSILON, "{told:?}");
    }

    fn p(x: i32, y: i32) -> Mark {
        Mark::Point(srava_prompt_builder::Point::new(x, y))
    }

    /// Only what the page has not drawn is sent, across strokes, so a
    /// drawing shown whole on every move is a trail drawn once.
    #[test]
    fn only_the_points_not_yet_drawn_are_sent() {
        let strokes = [stroke(&[(1, 1), (2, 2)]), stroke(&[(5, 5)])];
        assert_eq!(unsent(&strokes, 0).len(), 4);
        assert!(unsent(&strokes, 3).is_empty());
    }

    /// Two strokes are drawn as two lines: the pen is lifted before the
    /// first point of each stroke after the first, however much of the
    /// drawing the page already has.
    #[test]
    fn a_new_stroke_lifts_the_pen_before_its_first_point() {
        let strokes = [stroke(&[(1, 1), (2, 2)]), stroke(&[(5, 5)])];
        assert_eq!(unsent(&strokes, 0), [p(1, 1), p(2, 2), Mark::Lift, p(5, 5)]);
        assert_eq!(unsent(&strokes, 1), [p(2, 2), Mark::Lift, p(5, 5)]);
        assert_eq!(unsent(&strokes, 2), [Mark::Lift, p(5, 5)]);
    }

    /// Where the pointer has been is never in `Debug`.
    #[test]
    fn private_a_position_is_never_printed() {
        let position = Position { x: 123.5, y: 123.5 };
        assert!(!format!("{position:?}").contains("123.5"));
    }

    /// A drawn point is never in `Debug`, only that one was drawn.
    #[test]
    fn private_a_mark_point_is_never_printed() {
        let mark = Mark::Point(srava_prompt_builder::Point::new(1235, 1235));
        assert!(!format!("{mark:?}").contains("1235"));
    }
}
