//! Pure: state → what each screen shows. A screen is given the whole value
//! on every change (`prompt-builder/docs/design.md` §1), so this is all it
//! ever learns.

use crate::contract::{Drawing, Field, Listening, Permission, Text};
use crate::gesture::{Before, Lacking, Phase, Spoken, State, Told, Typing, Written};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shown {
    pub(crate) listening: Listening,
    pub(crate) field: Field,
    pub(crate) drawing: Drawing,
    pub(crate) lacking: Vec<Permission>,
    /// How many times a permission was found lacking: `lacking` is shown
    /// again each time, even unchanged.
    pub(crate) found: u64,
}

pub(crate) fn shown(state: &State) -> Shown {
    Shown {
        listening: listening(state),
        field: field(state),
        drawing: drawing(state),
        lacking: lacking(state.lacking),
        found: state.lacking.found,
    }
}

/// `Open` while the microphone gathers; `Ended` from the release, or from
/// `Final` arriving early while still armed, until the last words are
/// resolved (§2, Told while heard); then `Heard`, `NothingSaid`, `NotSent`
/// or `Stopped` a moment.
fn listening(state: &State) -> Listening {
    match &state.phase {
        Phase::Spoken(Spoken::Armed {
            words: Some(words),
            near,
            ended: true,
            ..
        }) => Listening::Ended {
            words: Some(Text::from(words)),
            near: *near,
        },
        Phase::Spoken(
            Spoken::Armed {
                words, level, near, ..
            }
            | Spoken::Held {
                words, level, near, ..
            },
        ) => Listening::Open {
            words: words.as_ref().map(Text::from),
            level: *level,
            near: *near,
        },
        Phase::Spoken(Spoken::Released { words, near, .. }) => Listening::Ended {
            words: words.as_ref().map(Text::from),
            near: *near,
        },
        Phase::Idle | Phase::Written(_) => match &state.told {
            Told::Nothing => Listening::Hidden,
            Told::Heard { words, near, .. } => Listening::Heard {
                words: Text::from(words),
                near: *near,
            },
            Told::NothingSaid { near, .. } => Listening::NothingSaid { near: *near },
            Told::NotSent { near, .. } => Listening::NotSent { near: *near },
            Told::Stopped { why, near, .. } => Listening::Stopped {
                why: *why,
                near: *near,
            },
        },
    }
}

fn field(state: &State) -> Field {
    match &state.phase {
        Phase::Written(
            Written::Armed {
                typing: Before::Open(text),
                ..
            }
            | Written::Ready {
                typing: Typing::Open(text),
                ..
            },
        ) => Field::Open(text.clone()),
        _ => Field::Closed,
    }
}

fn drawing(state: &State) -> Drawing {
    match &state.phase {
        Phase::Spoken(Spoken::Held {
            snapshot, drawn, ..
        })
        | Phase::Written(Written::Ready {
            snapshot,
            drawn,
            typing: Typing::Held,
            ..
        }) => Drawing::Over(snapshot.pointer_screen().clone(), drawn.strokes()),
        _ => Drawing::Hidden,
    }
}

fn lacking(lacking: Lacking) -> Vec<Permission> {
    let mut out = Vec::new();
    if lacking.capture {
        out.push(Permission::Capture);
    }
    if lacking.chord {
        out.push(Permission::Chord);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::Source::{Spoken as S, Written as W};
    use crate::contract::{Heard, Loudness, Press, Stopped, Taken};
    use crate::fixtures::*;
    use crate::gesture::{Effect, GestureId, Input, Wait, step};

    /// `Open` or `Ended` from a spoken press until the last words arrive:
    /// the gesture's `Final` or `GaveUp`, the wait for them running out, or
    /// the gesture abandoned while held. Read from what the gesture asked
    /// of the world and what it was told, not from its state, so the test
    /// does not restate `showing`. A `StopSpeech` beside the wait for
    /// `Final` is the release, which moves the panel to `Ended`, not away.
    #[test]
    fn heard_listening_is_pending_until_the_last_words_arrive() {
        let timelines: Vec<Vec<Input>> = vec![
            spoken(1, 1, "what is this"),
            vec![down(S), up()],
            vec![down(S), ready(1, 1), Input::Press(Press::Cancel)],
            vec![down(S), Input::Taken(GestureId::nth(1), Taken::Refused)],
            vec![
                down(S),
                ready(1, 1),
                Input::Heard(GestureId::nth(1), Heard::GaveUp),
            ],
            vec![down(S), ready(1, 1), last(1, Some("long"))],
            vec![
                down(S),
                ready(1, 1),
                down(S),
                ready(2, 2),
                up(),
                last(2, None),
            ],
            vec![
                down(S),
                ready(1, 1),
                words(1, "x"),
                up(),
                Input::Elapsed(GestureId::nth(1), Wait::Final),
            ],
            vec![
                down(S),
                ready(1, 1),
                up(),
                Input::Heard(GestureId::nth(1), Heard::GaveUp),
            ],
            vec![down(W), ready(1, 1), up(), typed(1, "x"), sent(1, "x")],
        ];
        for timeline in timelines {
            let mut state = State::default();
            let mut on = false;
            for input in timeline {
                let label = format!("{input:?}");
                let ended = matches!(
                    input,
                    Input::Heard(_, Heard::Final(_) | Heard::GaveUp)
                        | Input::Elapsed(_, Wait::Final)
                );
                let effects = step(&mut state, input);
                if ended {
                    on = false;
                }
                let released = effects
                    .iter()
                    .any(|e| matches!(e, Effect::After(_, Wait::Final, _)));
                for e in &effects {
                    match e {
                        Effect::StartSpeech(_) => on = true,
                        Effect::StopSpeech if !released => on = false,
                        _ => {}
                    }
                }
                let pending = matches!(
                    shown(&state).listening,
                    Listening::Open { .. } | Listening::Ended { .. }
                );
                assert_eq!(pending, on, "after {label}");
            }
        }
    }

    fn after(inputs: Vec<Input>) -> Shown {
        let (state, _) = run(inputs);
        shown(&state)
    }

    /// After the release the panel shows `Ended` with the words so far,
    /// never `NothingSaid` or `Heard` ahead of the last words — and never
    /// `Open`, since the microphone has closed.
    #[test]
    fn heard_the_panel_shows_ended_after_the_release_with_the_words_so_far() {
        assert_eq!(
            after(vec![down(S), ready(1, 1), words(1, "so far"), up()]).listening,
            Listening::Ended {
                words: Some(text("so far")),
                near: NEAR
            }
        );
        assert_eq!(
            after(vec![down(S), ready(1, 1), up()]).listening,
            Listening::Ended {
                words: None,
                near: NEAR
            }
        );
    }

    /// `Final` arriving while the capture is still pending does not show
    /// `Heard` before anything is actually sent: the words are known, but
    /// nothing is resolved — sent, or not — until the capture lands or the
    /// chord is released first.
    #[test]
    fn heard_words_finalized_before_the_capture_lands_show_ended_not_heard() {
        let s = after(vec![down(S), last(1, Some("early"))]);
        assert_eq!(
            s.listening,
            Listening::Ended {
                words: Some(text("early")),
                near: NEAR
            }
        );
    }

    #[test]
    fn heard_the_wait_running_out_says_not_sent() {
        let s = after(vec![
            down(S),
            ready(1, 1),
            words(1, "x"),
            up(),
            Input::Elapsed(GestureId::nth(1), Wait::Final),
        ]);
        assert_eq!(s.listening, Listening::NotSent { near: NEAR });
    }

    #[test]
    fn heard_a_lingering_not_sent_does_not_hide_a_new_press() {
        let s = after(vec![
            down(S),
            ready(1, 1),
            up(),
            Input::Elapsed(GestureId::nth(1), Wait::Final),
            down(S),
            Input::Elapsed(GestureId::nth(1), Wait::Shown),
        ]);
        assert!(matches!(s.listening, Listening::Open { .. }));
    }

    /// The same guarantee, put where it can fail: a stale `Shown` timer from
    /// an earlier gesture's `NotSent` must not clear a later gesture's own
    /// `NotSent` — `Told::id` must tell them apart.
    #[test]
    fn heard_a_lingering_not_sents_stale_timer_does_not_hide_a_later_ones() {
        let s = after(vec![
            down(S),
            ready(1, 1),
            up(),
            Input::Elapsed(GestureId::nth(1), Wait::Final),
            down(S),
            ready(2, 2),
            up(),
            Input::Elapsed(GestureId::nth(2), Wait::Final),
            Input::Elapsed(GestureId::nth(1), Wait::Shown),
        ]);
        assert_eq!(s.listening, Listening::NotSent { near: NEAR });
    }

    /// Words heard before the capture lands are shown `Open`; when the
    /// chord is then let go before it lands, the panel resolves straight to
    /// `NotSent` — never lingering on `Open` or `Heard`.
    #[test]
    fn heard_a_chord_that_beats_the_capture_shows_not_sent_if_words_were_heard() {
        let mut state = State::default();
        step(&mut state, down(S));
        step(&mut state, words(1, "still going"));
        assert!(
            matches!(shown(&state).listening, Listening::Open { .. }),
            "open while armed and words are still coming in"
        );
        step(&mut state, up());
        assert_eq!(shown(&state).listening, Listening::NotSent { near: NEAR });
    }

    #[test]
    fn heard_the_words_so_far_and_the_room_are_shown_while_open() {
        let s = after(vec![
            down(S),
            words(1, "what"),
            Input::Heard(GestureId::nth(1), Heard::Level(Loudness::new(0.5))),
        ]);
        assert_eq!(
            s.listening,
            Listening::Open {
                words: Some(text("what")),
                level: Loudness::new(0.5),
                near: NEAR
            }
        );
    }

    #[test]
    fn heard_the_words_sent_stay_up_a_moment_then_go() {
        assert_eq!(
            after(spoken(1, 1, "hi")).listening,
            Listening::Heard {
                words: text("hi"),
                near: NEAR
            }
        );
        let mut inputs = spoken(1, 1, "hi");
        inputs.push(Input::Elapsed(GestureId::nth(1), Wait::Shown));
        assert_eq!(after(inputs).listening, Listening::Hidden);
    }

    #[test]
    fn heard_the_last_gestures_linger_does_not_hide_a_new_press() {
        let mut inputs = spoken(1, 1, "hi");
        inputs.extend([down(S), Input::Elapsed(GestureId::nth(1), Wait::Shown)]);
        assert!(matches!(after(inputs).listening, Listening::Open { .. }));
    }

    #[test]
    fn sealed_nothing_said_is_shown_a_moment_when_nothing_was_heard() {
        let s = after(vec![down(S), ready(1, 1), up(), last(1, None)]);
        assert_eq!(s.listening, Listening::NothingSaid { near: NEAR });
    }

    #[test]
    fn the_listening_panel_is_only_for_a_spoken_gesture_the_field_only_for_a_written_one() {
        let written = after(vec![down(W), ready(1, 1), up(), typed(1, "why")]);
        assert_eq!(written.listening, Listening::Hidden);
        assert_eq!(written.field, Field::Open(text("why")));
        let spoken = after(vec![down(S), ready(1, 1), up()]);
        assert_eq!(spoken.field, Field::Closed);
    }

    #[test]
    fn the_field_opens_only_once_the_chord_is_let_go() {
        assert_eq!(after(vec![down(W), ready(1, 1)]).field, Field::Closed);
        assert_eq!(
            after(vec![down(W), ready(1, 1), up()]).field,
            Field::Open(Text::default())
        );
    }

    #[test]
    fn the_drawing_is_over_the_pointers_screen_while_held_and_hidden_after() {
        let held = after(vec![
            down(S),
            ready(1, 1),
            moved(1, 100, 100),
            moved(1, 400, 400),
        ]);
        let Drawing::Over(screen, strokes) = held.drawing else {
            panic!("over")
        };
        assert_eq!(screen.id.as_str(), "pointer's");
        assert_eq!(strokes.len(), 1);
        assert_eq!(
            after(vec![
                down(S),
                ready(1, 1),
                moved(1, 100, 100),
                moved(1, 400, 400),
                up()
            ])
            .drawing,
            Drawing::Hidden
        );
    }

    #[test]
    fn sealed_a_refused_capture_shows_capture_lacking_until_a_capture_lands() {
        let refused = vec![down(S), Input::Taken(GestureId::nth(1), Taken::Refused)];
        assert_eq!(after(refused).lacking, [Permission::Capture]);
        let landed = vec![
            down(S),
            Input::Taken(GestureId::nth(1), Taken::Refused),
            down(S),
            ready(2, 2),
        ];
        assert!(after(landed).lacking.is_empty());
    }

    #[test]
    fn sealed_a_lost_chord_shows_chord_lacking_until_the_next_press() {
        assert_eq!(
            after(vec![Input::Press(Press::Lost)]).lacking,
            [Permission::Chord]
        );
        assert!(
            after(vec![Input::Press(Press::Lost), down(S)])
                .lacking
                .is_empty()
        );
    }

    /// A capture that could not be made is told, not silently abandoned
    /// (`prompt-builder/docs/design.md` §2, Nothing empty is sent).
    #[test]
    fn sealed_an_unavailable_capture_while_spoken_is_told_why() {
        let s = after(vec![
            down(S),
            words(1, "x"),
            Input::Taken(GestureId::nth(1), Taken::Unavailable),
        ]);
        assert_eq!(
            s.listening,
            Listening::Stopped {
                why: Stopped::Unavailable,
                near: NEAR
            }
        );
    }

    /// The same capture, while a written gesture was already typing: the
    /// words needed no screen, so they are kept rather than lost.
    #[test]
    fn sealed_an_unavailable_capture_while_written_keeps_the_field_open_with_its_words() {
        let s = after(vec![
            down(W),
            up(),
            typed(1, "draft"),
            Input::Taken(GestureId::nth(1), Taken::Unavailable),
        ]);
        assert_eq!(s.field, Field::Open(text("draft")));
    }

    /// The same, once the words were already sent and waiting only on the
    /// capture: restored to the field, editable, rather than lost.
    #[test]
    fn sealed_an_unavailable_capture_while_written_restores_sent_words_to_the_field() {
        let s = after(vec![
            down(W),
            up(),
            typed(1, "draft"),
            sent(1, "draft"),
            Input::Taken(GestureId::nth(1), Taken::Unavailable),
        ]);
        assert_eq!(s.field, Field::Open(text("draft")));
    }

    /// Speech giving up while the chord is still held ends the gesture, and
    /// the person is told why, not left with a panel that vanished.
    #[test]
    fn sealed_speech_giving_up_while_held_is_told_why() {
        let s = after(vec![
            down(S),
            ready(1, 1),
            Input::Heard(GestureId::nth(1), Heard::GaveUp),
        ]);
        assert_eq!(
            s.listening,
            Listening::Stopped {
                why: Stopped::GaveUp,
                near: NEAR
            }
        );
    }

    /// Another chord taking over ends a spoken gesture, and the person is
    /// told why.
    #[test]
    fn sealed_a_cancel_while_spoken_is_told_why() {
        let s = after(vec![down(S), ready(1, 1), Input::Press(Press::Cancel)]);
        assert_eq!(
            s.listening,
            Listening::Stopped {
                why: Stopped::Cancelled,
                near: NEAR
            }
        );
    }
}
