//! Pure: pointer moves → `Stroke`s in the picture's pixels, whether they are
//! meant, the region a drawing covers, and the marks a drawing is made of.
//!
//! A move is converted by the pointer's screen's own `Mapping`, once, here.
//! A move outside that screen's picture is not drawn: the drawing keeps its
//! last good shape, and a return starts a new stroke, because a line across
//! the edge is a line the person never drew (`prompt-builder/docs/design.md`
//! §2, Inside the capture). A pause longer than `MARK_GAP` within the same
//! screen also begins a new stroke, so six circles drawn with pauses between
//! them become six marks even when the pointer never leaves.

use std::fmt;

use crate::contract::{
    CapturePixels, DisplayPoints, NonEmpty, Point, Rect, Region, Screen, Size, Stroke,
};

/// How far a drawing must reach, on at least one axis and in the screen's
/// points, before it is meant.
///
/// A hand resting on the mouse while the chord is held moves it by a few
/// points, and a pause is not a gesture. Measured against real drawing
/// (`prompt-builder/docs/conventions.md`, Writing).
pub(crate) const DOT: i64 = 12;

/// Ticks of no drawing before a new mark begins. A person who pauses this
/// long between strokes was pointing at something different. Measured in
/// the same unit the builder passes — milliseconds from a monotonic clock.
pub(crate) const MARK_GAP: u64 = 400;

/// A group of strokes drawn close together in time, with the cumulative
/// speech at the moment the mark began. A single interaction may produce
/// several marks as the person circles different parts of the screen.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Mark {
    pub(crate) strokes: NonEmpty<Stroke>,
    /// The words the person had said (cumulative) when this mark's first
    /// stroke began.
    pub(crate) speech_at_start: String,
}

impl fmt::Debug for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mark")
            .field("strokes", &self.strokes.len())
            .finish_non_exhaustive()
    }
}

/// One stroke in progress, with the tick and speech that belong to it —
/// held together so a mark's boundary and its speech can never point at a
/// different stroke than its points came from.
#[derive(Clone, PartialEq, Eq)]
struct InProgress {
    points: NonEmpty<Point<CapturePixels>>,
    /// Tick when the first point was added.
    started: u64,
    /// Tick when the last point was added.
    ended: u64,
    /// Cumulative speech when the first point was added.
    speech: String,
}

impl InProgress {
    fn one(point: Point<CapturePixels>, tick: u64, speech: &str) -> Self {
        Self {
            points: NonEmpty::new(point, Vec::new()),
            started: tick,
            ended: tick,
            speech: speech.to_owned(),
        }
    }
}

/// What has been drawn so far, over one screen.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Drawn {
    strokes: Vec<InProgress>,
    /// The last move left the picture, so the next one inside begins anew.
    left: bool,
    /// The least and greatest move on each axis, in the screen's points.
    reach: Option<(Point<DisplayPoints>, Point<DisplayPoints>)>,
}

impl fmt::Debug for Drawn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Drawn")
            .field("strokes", &self.strokes.len())
            .field("left", &self.left)
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

impl Drawn {
    pub(crate) fn moved(
        &mut self,
        screen: &Screen,
        at: Point<DisplayPoints>,
        tick: u64,
        speech: &str,
    ) {
        let Some(mapping) = screen.mapping() else {
            return;
        };
        let point = mapping.to_capture(at);
        if !screen.image.bounds().contains(point) {
            self.left = true;
            return;
        }
        match self.strokes.last_mut() {
            Some(stroke) if !self.left => {
                let gap = tick.saturating_sub(stroke.ended) > MARK_GAP;
                if gap {
                    self.strokes.push(InProgress::one(point, tick, speech));
                } else {
                    stroke.points.push(point);
                    stroke.ended = tick;
                }
            }
            _ => self.strokes.push(InProgress::one(point, tick, speech)),
        }
        self.left = false;
        self.reach = Some(match self.reach {
            None => (at, at),
            Some((least, most)) => (
                Point::new(least.x().min(at.x()), least.y().min(at.y())),
                Point::new(most.x().max(at.x()), most.y().max(at.y())),
            ),
        });
    }

    /// Never true and then false: a reach only grows.
    pub(crate) fn is_meant(&self) -> bool {
        self.reach.is_some_and(|(least, most)| {
            i64::from(most.x()) - i64::from(least.x()) > DOT
                || i64::from(most.y()) - i64::from(least.y()) > DOT
        })
    }

    /// Empty unless the drawing is meant.
    pub(crate) fn strokes(&self) -> Vec<Stroke> {
        if !self.is_meant() {
            return Vec::new();
        }
        self.strokes
            .iter()
            .map(|s| Stroke::new(s.points.clone()))
            .collect()
    }

    /// Groups the drawing's strokes into marks, segmented by temporal
    /// gaps. A gap longer than `MARK_GAP` ticks between the end of one
    /// stroke and the start of the next begins a new mark. Returns empty
    /// if the drawing is not meant.
    pub(crate) fn marks(&self) -> Vec<Mark> {
        if !self.is_meant() {
            return Vec::new();
        }
        groups(&self.strokes)
            .into_iter()
            .filter_map(|group| {
                let speech = group
                    .first()
                    .expect("groups never produces an empty group")
                    .speech
                    .clone();
                let strokes = group
                    .iter()
                    .map(|s| Stroke::new(s.points.clone()))
                    .collect();
                NonEmpty::from_vec(strokes).map(|strokes| Mark {
                    strokes,
                    speech_at_start: speech,
                })
            })
            .collect()
    }
}

/// Splits strokes into runs with no `MARK_GAP` between one stroke's end and
/// the next's start. Empty in, empty out.
fn groups(strokes: &[InProgress]) -> Vec<&[InProgress]> {
    let mut groups = Vec::new();
    let mut start = 0;
    for i in 1..strokes.len() {
        if strokes[i].started.saturating_sub(strokes[i - 1].ended) > MARK_GAP {
            groups.push(&strokes[start..i]);
            start = i;
        }
    }
    if !strokes.is_empty() {
        groups.push(&strokes[start..]);
    }
    groups
}

/// The region a drawing points at, within a picture of `whole`.
///
/// Not the drawing's own extent. Someone circling a word means the word,
/// and someone underlining a line means the line above the stroke — so
/// the box is padded about its own centre and held to a floor on each
/// axis. The floor is what makes underlining work at all: an underline is
/// a box a few pixels high whose subject is the text above it, and a
/// floor grows the box until it contains that text.
///
/// Growing about the centre rather than the origin is what stops a region
/// near an edge sliding away from what it pointed at as it is enlarged.
///
/// Derived from the strokes, never stored in their place: a box is
/// recoverable from strokes and strokes are not recoverable from a box.
pub(crate) fn region(strokes: &NonEmpty<Stroke>, whole: Size<CapturePixels>) -> Region {
    let points = || strokes.iter().flat_map(|s| s.points().iter().copied());
    // At least one stroke, and a stroke at least one point, so each of these
    // folds over something.
    let min_x = points().map(Point::x).min().unwrap_or(0);
    let max_x = points().map(Point::x).max().unwrap_or(0);
    let min_y = points().map(Point::y).min().unwrap_or(0);
    let max_y = points().map(Point::y).max().unwrap_or(0);

    let (x, w) = widen(min_x, max_x - min_x, whole.width());
    let (y, h) = widen(min_y, max_y - min_y, whole.height());
    Rect::new(Point::new(x, y), Size::new(w, h))
}

/// How much of a region's own size is added around it.
///
/// A person circling a word circles the word, and a crop to exactly that is a
/// picture of a word with no clue what it was part of. The padding is what
/// makes it arrive as a place on a screen, not a fragment.
const PADDING: f64 = 0.18;

/// The smallest fraction of an axis a region may be.
///
/// What makes an underline work, and what catches a flick that would
/// otherwise crop to nothing.
const FLOOR: f64 = 0.14;

/// One axis of a region: padded, floored, grown about its middle, and held
/// inside `whole`.
///
/// In `f64` because the padding and the floor are fractions. The length is
/// made whole pixels first and the start is placed against that, so the two
/// cannot round apart: rounded separately, a length and a start that both
/// land on a half end one pixel past the picture.
fn widen(start: i32, length: i32, whole: u32) -> (i32, u32) {
    let middle = f64::from(start) + f64::from(length) / 2.0;
    let grown = (f64::from(length) * PADDING.mul_add(2.0, 1.0))
        .max(f64::from(whole) * FLOOR)
        .min(f64::from(whole));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "held between 1 and a picture's own extent"
    )]
    let grown = (grown.round() as u32).clamp(1, whole.max(1));
    // Placed from the middle, then slid back inside rather than clipped: a
    // region that hit an edge must keep its size and move, or it stops
    // containing what it was grown to contain.
    let furthest = f64::from(whole.saturating_sub(grown));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped into a picture's own bounds, which fit an i32"
    )]
    let start = (middle - f64::from(grown) / 2.0)
        .round()
        .clamp(0.0, furthest) as i32;
    (start, grown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{image, screen};

    /// A 1920x1080 screen at the desktop's origin, pictured at half size.
    fn half() -> Screen {
        screen("a", 0, image(1, 960, 540))
    }

    fn drawn(screen: &Screen, moves: &[(i32, i32)]) -> Drawn {
        let mut drawn = Drawn::default();
        for (i, &(x, y)) in moves.iter().enumerate() {
            let tick = i as u64 * 10;
            drawn.moved(screen, Point::new(x, y), tick, "");
        }
        drawn
    }

    fn drawn_at(screen: &Screen, moves: &[(i32, i32, u64, &str)]) -> Drawn {
        let mut drawn = Drawn::default();
        for &(x, y, tick, speech) in moves {
            drawn.moved(screen, Point::new(x, y), tick, speech);
        }
        drawn
    }

    fn points(stroke: &Stroke) -> Vec<(i32, i32)> {
        stroke.points().iter().map(|p| (p.x(), p.y())).collect()
    }

    #[test]
    fn a_drawing_within_a_dot_is_not_meant() {
        let drawn = drawn(&half(), &[(100, 100), (110, 108)]);
        assert!(!drawn.is_meant());
        assert!(drawn.strokes().is_empty());
        assert!(drawn.marks().is_empty());
    }

    #[test]
    fn a_drawing_past_a_dot_on_one_axis_is_meant_in_the_pictures_pixels() {
        let drawn = drawn(&half(), &[(100, 100), (114, 100)]);
        assert!(drawn.is_meant());
        assert_eq!(points(&drawn.strokes()[0]), [(50, 50), (57, 50)]);
    }

    #[test]
    fn a_drawing_on_a_second_display_converts_into_its_own_picture() {
        let right = screen("b", 1920, image(2, 960, 540));
        let drawn = drawn(&right, &[(1920, 0), (1960, 40)]);
        assert_eq!(points(&drawn.strokes()[0]), [(0, 0), (20, 20)]);
    }

    #[test]
    fn in_capture_a_move_off_the_screen_is_not_drawn() {
        let drawn = drawn(&half(), &[(100, 100), (200, 100), (2500, 100)]);
        assert_eq!(points(&drawn.strokes()[0]), [(50, 50), (100, 50)]);
    }

    #[test]
    fn in_capture_a_drawing_that_leaves_keeps_its_last_good_shape() {
        let before = drawn(&half(), &[(100, 100), (200, 100)]);
        let after = drawn(&half(), &[(100, 100), (200, 100), (-5, 100), (2500, 900)]);
        assert_eq!(before.strokes(), after.strokes());
    }

    #[test]
    fn in_capture_a_return_after_leaving_starts_a_new_stroke() {
        let drawn = drawn(
            &half(),
            &[(100, 100), (200, 100), (2500, 100), (300, 300), (320, 300)],
        );
        let strokes = drawn.strokes();
        assert_eq!(strokes.len(), 2, "the edge was drawn across");
        assert_eq!(points(&strokes[1]), [(150, 150), (160, 150)]);
    }

    fn one_stroke(from: (i32, i32), to: (i32, i32)) -> NonEmpty<Stroke> {
        NonEmpty::new(
            Stroke::new(NonEmpty::new(
                Point::new(from.0, from.1),
                vec![Point::new(to.0, to.1)],
            )),
            Vec::new(),
        )
    }

    #[test]
    fn a_region_is_padded_around_what_was_drawn() {
        let region = region(&one_stroke((400, 400), (600, 600)), Size::new(1000, 1000));
        assert_eq!(region.size(), Size::new(272, 272));
        assert_eq!((region.origin().x(), region.origin().y()), (364, 364));
    }

    #[test]
    fn an_underline_grows_to_contain_the_line_above_it() {
        let region = region(&one_stroke((350, 500), (650, 504)), Size::new(1000, 1000));
        assert_eq!(region.size().height(), 140);
        assert_eq!(region.origin().y() + 70, 502);
    }

    #[test]
    fn in_capture_a_region_at_an_edge_keeps_its_size_and_stays_inside() {
        let region = region(&one_stroke((0, 0), (100, 100)), Size::new(1000, 1000));
        assert_eq!(region.size(), Size::new(140, 140));
        assert_eq!((region.origin().x(), region.origin().y()), (0, 0));
    }

    #[test]
    fn in_capture_a_region_at_the_far_edge_ends_inside_at_every_size() {
        for side in 1..=400_u32 {
            let last = i32::try_from(side - 1).expect("small");
            let r = region(
                &one_stroke((last, last), (last, last)),
                Size::new(side, side),
            );
            let end = |s: i32, l: u32| i64::from(s) + i64::from(l);
            assert!(
                end(r.origin().x(), r.size().width()) <= i64::from(side),
                "{r:?}"
            );
            assert!(
                end(r.origin().y(), r.size().height()) <= i64::from(side),
                "{r:?}"
            );
        }
    }

    // ── marks ────────────────────────────────────────────────────────────

    #[test]
    fn a_mark_debugs_without_its_speech() {
        let marks = drawn_at(
            &half(),
            &[(100, 100, 0, "a secret"), (200, 200, 10, "a secret")],
        )
        .marks();
        let printed = format!("{marks:?}");
        assert!(!printed.contains("secret"), "{printed}");
    }

    #[test]
    fn a_drawing_debugs_without_its_speech() {
        let drawn = drawn_at(&half(), &[(100, 100, 0, "a secret")]);
        let printed = format!("{drawn:?}");
        assert!(!printed.contains("secret"), "{printed}");
    }

    #[test]
    fn a_drawing_not_meant_has_no_marks() {
        let drawn = drawn(&half(), &[(100, 100), (110, 108)]);
        assert!(drawn.marks().is_empty());
    }

    #[test]
    fn a_continuous_drawing_is_one_mark() {
        let drawn = drawn(&half(), &[(100, 100), (200, 200), (300, 300)]);
        let marks = drawn.marks();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].strokes.len(), 1);
    }

    #[test]
    fn strokes_separated_by_a_gap_become_separate_marks() {
        let s = &half();
        let drawn = drawn_at(
            s,
            &[
                // Mark 1: circle area A
                (100, 100, 0, "this button"),
                (200, 200, 10, "this button"),
                (300, 300, 20, "this button"),
                // Off screen to start new stroke
                (2500, 100, 30, "this button"),
                // Back on screen, but after MARK_GAP
                (500, 500, 500, "and this dropdown"),
                (600, 600, 510, "and this dropdown"),
                (700, 700, 520, "and this dropdown"),
            ],
        );
        let marks = drawn.marks();
        assert_eq!(marks.len(), 2, "the temporal gap splits the marks");
        assert_eq!(marks[0].speech_at_start, "this button");
        assert_eq!(marks[1].speech_at_start, "and this dropdown");
    }

    #[test]
    fn strokes_within_the_gap_stay_in_one_mark() {
        let s = &half();
        let drawn = drawn_at(
            s,
            &[
                (100, 100, 0, "hi"),
                (200, 200, 10, "hi"),
                // Off screen, new stroke, but within MARK_GAP
                (2500, 100, 20, "hi"),
                (300, 300, 100, "hi"),
                (400, 400, 110, "hi"),
            ],
        );
        let marks = drawn.marks();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].strokes.len(), 2);
    }

    #[test]
    fn mark_speech_records_cumulative_words_at_start() {
        let s = &half();
        let drawn = drawn_at(
            s,
            &[
                (100, 100, 0, "this"),
                (200, 200, 10, "this button"),
                (2500, 0, 20, "this button"),
                (500, 500, 500, "this button and also"),
                (600, 600, 510, "this button and also this"),
            ],
        );
        let marks = drawn.marks();
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].speech_at_start, "this");
        assert_eq!(marks[1].speech_at_start, "this button and also");
    }

    #[test]
    fn three_marks_from_three_temporal_groups() {
        let s = &half();
        let drawn = drawn_at(
            s,
            &[
                // Mark 1
                (100, 100, 0, "first"),
                (200, 200, 10, "first"),
                (2500, 0, 20, "first"),
                // Mark 2
                (300, 300, 500, "second"),
                (400, 400, 510, "second"),
                (2500, 0, 520, "second"),
                // Mark 3
                (600, 600, 1000, "third"),
                (700, 700, 1010, "third"),
            ],
        );
        let marks = drawn.marks();
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[0].speech_at_start, "first");
        assert_eq!(marks[1].speech_at_start, "second");
        assert_eq!(marks[2].speech_at_start, "third");
    }

    #[test]
    fn a_pause_on_the_same_screen_splits_into_separate_marks() {
        let s = &half();
        let drawn = drawn_at(
            s,
            &[
                // Mark 1: circle top-left
                (100, 100, 0, "this"),
                (200, 200, 10, "this"),
                // No off-screen move — just a pause > MARK_GAP
                // Mark 2: circle bottom-right
                (600, 600, 500, "this and that"),
                (700, 700, 510, "this and that"),
            ],
        );
        let marks = drawn.marks();
        assert_eq!(
            marks.len(),
            2,
            "a pause splits marks without leaving the screen"
        );
        assert_eq!(marks[0].speech_at_start, "this");
        assert_eq!(marks[1].speech_at_start, "this and that");
    }
}
