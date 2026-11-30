//! Prompt Builder's `ListeningScreen`, read for the panel: the whole value it
//! is shown, and the bars the room has scrolled through. How long a panel
//! stays up is Prompt Builder's (its `Clock`); this only draws what it is
//! given (`prompt-builder/docs/design.md` §1).

use srava_prompt_builder::{Listening, Stopped};

use super::{
    CANCELLED, Frame, GAVE_UP, LISTENING, NOT_SENT, NOTHING, Step, UNAVAILABLE, WAVE_BAR,
    WAVE_COUNT, bar, thickness,
};

/// The panel, as the values it has been shown.
#[derive(Debug, Default)]
pub struct Listened {
    bars: [f32; WAVE_COUNT],
    /// What was last shown, by kind: `None` is down.
    was: Option<Kind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Open,
    Ended,
    Heard,
    NothingSaid,
    NotSent,
    Stopped,
}

impl Listened {
    /// What the window should do for `listening`, and what to draw.
    pub fn show(&mut self, listening: &Listening) -> (Step, Option<Frame>) {
        let (kind, frame) = match listening {
            Listening::Hidden => {
                let step = if self.was.take().is_some() {
                    Step::Hide
                } else {
                    Step::Still
                };
                return (step, None);
            }
            Listening::Open { words, level, .. } => {
                if self.was != Some(Kind::Open) {
                    self.bars = [0.0; WAVE_COUNT];
                }
                self.bars.rotate_left(1);
                self.bars[WAVE_COUNT - 1] = bar(level.get());
                (
                    Kind::Open,
                    Frame {
                        line: words
                            .as_ref()
                            .map_or_else(|| LISTENING.to_owned(), |w| w.as_str().to_owned()),
                        bars: self.bars.map(thickness),
                        open: true,
                    },
                )
            }
            Listening::Ended { words, .. } => (
                Kind::Ended,
                Frame {
                    line: words
                        .as_ref()
                        .map_or_else(String::new, |w| w.as_str().to_owned()),
                    bars: [WAVE_BAR; WAVE_COUNT],
                    open: false,
                },
            ),
            Listening::Heard { words, .. } => (
                Kind::Heard,
                Frame {
                    line: words.as_str().to_owned(),
                    bars: [WAVE_BAR; WAVE_COUNT],
                    open: false,
                },
            ),
            Listening::NothingSaid { .. } => (
                Kind::NothingSaid,
                Frame {
                    line: NOTHING.to_owned(),
                    bars: [WAVE_BAR; WAVE_COUNT],
                    open: false,
                },
            ),
            Listening::NotSent { .. } => (
                Kind::NotSent,
                Frame {
                    line: NOT_SENT.to_owned(),
                    bars: [WAVE_BAR; WAVE_COUNT],
                    open: false,
                },
            ),
            Listening::Stopped { why, .. } => (
                Kind::Stopped,
                Frame {
                    line: match why {
                        Stopped::Unavailable => UNAVAILABLE.to_owned(),
                        Stopped::GaveUp => GAVE_UP.to_owned(),
                        Stopped::Cancelled => CANCELLED.to_owned(),
                    },
                    bars: [WAVE_BAR; WAVE_COUNT],
                    open: false,
                },
            ),
        };
        // A new gesture's `Open` over a lingering panel is a new appearance,
        // hung from the pointer again.
        let step = match (self.was, kind) {
            (None, _)
            | (
                Some(Kind::Heard | Kind::NothingSaid | Kind::NotSent | Kind::Ended | Kind::Stopped),
                Kind::Open,
            ) => Step::Appear,
            _ => Step::Redraw,
        };
        self.was = Some(kind);
        (step, Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use srava_prompt_builder::{DisplayPoints, Listening, Loudness, Point, Text};

    const NEAR: Point<DisplayPoints> = Point::new(0, 0);

    fn open(words: Option<&str>, level: f32) -> Listening {
        Listening::Open {
            words: words.map(Text::new),
            level: Loudness::new(level),
            near: NEAR,
        }
    }

    #[test]
    fn open_appears_and_says_it_is_listening_until_there_are_words() {
        let mut panel = Listened::default();
        let (step, frame) = panel.show(&open(None, 0.5));
        assert_eq!(step, Step::Appear);
        let frame = frame.expect("drawn");
        assert_eq!(frame.line, LISTENING);
        assert!(frame.open);
    }

    #[test]
    fn each_open_scrolls_one_bar_in_from_the_right() {
        let mut panel = Listened::default();
        panel.show(&open(None, 0.0));
        let (_, frame) = panel.show(&open(None, 1.0));
        let bars = frame.expect("drawn").bars;
        assert!(bars[WAVE_COUNT - 1] > bars[0]);
    }

    #[test]
    fn heard_is_the_words_with_the_bars_flat() {
        let mut panel = Listened::default();
        panel.show(&open(Some("hi"), 0.5));
        let (step, frame) = panel.show(&Listening::Heard {
            words: Text::new("hi"),
            near: NEAR,
        });
        assert_eq!(step, Step::Redraw);
        let frame = frame.expect("drawn");
        assert_eq!(frame.line, "hi");
        assert!(!frame.open);
        assert!(
            frame
                .bars
                .iter()
                .all(|bar| (bar - WAVE_BAR).abs() < f64::EPSILON),
            "the bars are not flat: {:?}",
            frame.bars
        );
    }

    #[test]
    fn ended_shows_the_words_so_far_with_no_listening_line_and_flat_bars() {
        let mut panel = Listened::default();
        panel.show(&open(Some("still go"), 0.5));
        let (step, frame) = panel.show(&Listening::Ended {
            words: Some(Text::new("still go")),
            near: NEAR,
        });
        assert_eq!(step, Step::Redraw);
        let frame = frame.expect("drawn");
        assert_eq!(frame.line, "still go");
        assert!(!frame.open);
        assert!(
            frame
                .bars
                .iter()
                .all(|bar| (bar - WAVE_BAR).abs() < f64::EPSILON),
            "the bars are not flat: {:?}",
            frame.bars
        );
    }

    /// The property "the panel never claims a closed microphone": with no
    /// words yet, `Ended` must not say `LISTENING` or claim `open: true`.
    /// `Listening::Open { words: None, .. }` looks the same at a glance, but
    /// `Open` always draws `LISTENING` with `open: true` regardless of
    /// `words`, so this guards against the two being conflated.
    #[test]
    fn ended_with_no_words_never_claims_a_listening_microphone() {
        let mut panel = Listened::default();
        panel.show(&open(None, 0.2));
        let (_, frame) = panel.show(&Listening::Ended {
            words: None,
            near: NEAR,
        });
        let frame = frame.expect("drawn");
        assert_ne!(frame.line, LISTENING);
        assert!(!frame.open);
    }

    #[test]
    fn a_new_gesture_over_an_ended_panel_appears_anew() {
        let mut panel = Listened::default();
        panel.show(&Listening::Ended {
            words: None,
            near: NEAR,
        });
        assert_eq!(panel.show(&open(None, 0.2)).0, Step::Appear);
    }

    #[test]
    fn nothing_said_says_so() {
        let mut panel = Listened::default();
        let (_, frame) = panel.show(&Listening::NothingSaid { near: NEAR });
        assert_eq!(frame.expect("drawn").line, NOTHING);
    }

    #[test]
    fn not_sent_says_so() {
        let mut panel = Listened::default();
        let (_, frame) = panel.show(&Listening::NotSent { near: NEAR });
        let frame = frame.expect("drawn");
        assert_eq!(frame.line, NOT_SENT);
        assert!(!frame.open);
        assert!(
            frame
                .bars
                .iter()
                .all(|bar| (bar - WAVE_BAR).abs() < f64::EPSILON),
            "the bars are not flat: {:?}",
            frame.bars
        );
    }

    #[test]
    fn stopped_says_why() {
        for (why, line) in [
            (Stopped::Unavailable, UNAVAILABLE),
            (Stopped::GaveUp, GAVE_UP),
            (Stopped::Cancelled, CANCELLED),
        ] {
            let mut panel = Listened::default();
            let (_, frame) = panel.show(&Listening::Stopped { why, near: NEAR });
            let frame = frame.expect("drawn");
            assert_eq!(frame.line, line, "{why:?}");
            assert!(!frame.open);
        }
    }

    #[test]
    fn hidden_takes_it_down_once() {
        let mut panel = Listened::default();
        panel.show(&open(None, 0.1));
        assert_eq!(panel.show(&Listening::Hidden).0, Step::Hide);
        assert_eq!(panel.show(&Listening::Hidden).0, Step::Still);
    }

    #[test]
    fn a_new_gesture_over_a_lingering_panel_appears_anew() {
        let mut panel = Listened::default();
        panel.show(&Listening::Heard {
            words: Text::new("old"),
            near: NEAR,
        });
        assert_eq!(panel.show(&open(None, 0.2)).0, Step::Appear);
    }
}
