//! One pure function: state × (`Press` | `Taken` | `Heard` | `Typed` | a
//! pointer move | the clock | a crop | a `Grant`) → state × what to do
//! (`prompt-builder/docs/design.md` §3). Every rule of Prompt Builder is
//! here, in `drawing`, in `prompt`, or in `showing`.
//!
//! What a port reports carries the `GestureId` it was started for, and a
//! report for any gesture but the current one is dropped here: nothing
//! captured for one gesture reaches another (§2, One moment).

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::contract::{
    Chat, ContentBlock, DisplayPoints, Grant, Heard, Image, Loudness, Moment, Permission, Point,
    Press, Prompt, Region, Snapshot, Source, Stopped, Taken, Text, Typed,
};
use crate::drawing::{self, Drawn, Mark};
use crate::nonempty::NonEmptyText;
use crate::prompt::{self, Sealed};

/// How long a spoken gesture waits for `Final` after the release. A
/// transcriber runs its last pass after the release, over everything said,
/// so how long that takes grows with the utterance: measured at 2.0 s for
/// 35 s of speech on a desktop CPU, about 57 ms a second. Five seconds
/// covers some 85 s of speech. Too short sends nothing; too long only keeps
/// a person waiting. Typing is already final, so a written gesture waits for
/// nothing.
pub(crate) const FINAL_WAIT: Duration = Duration::from_secs(5);
/// How long `Heard` stays up: long enough to read a sentence, gone before an
/// answer arrives.
pub(crate) const HEARD_FOR: Duration = Duration::from_secs(2);
/// How long `NothingSaid` stays up: long enough to read three words.
pub(crate) const NOTHING_SAID_FOR: Duration = Duration::from_millis(1_200);
/// How long `NotSent` stays up: as long as `NothingSaid`, for as few words.
pub(crate) const NOT_SENT_FOR: Duration = Duration::from_millis(1_200);

/// Names one gesture, minted on its press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GestureId(u64);

#[cfg(test)]
impl GestureId {
    pub(crate) const fn nth(n: u64) -> Self {
        Self(n)
    }
}

/// What a clock was started for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// A spoken gesture's `Final`.
    Final,
    /// How long `Heard`, `NothingSaid` or `NotSent` stays up.
    Shown,
}

#[derive(Debug)]
pub(crate) enum Input {
    Press(Press),
    Taken(GestureId, Taken),
    Heard(GestureId, Heard),
    /// What the field reports, for the written gesture whose press started it.
    Typed(GestureId, Typed),
    Moved(GestureId, Point<DisplayPoints>, u64),
    Elapsed(GestureId, Wait),
    Cropped(u64, usize, Option<Image>),
    Grant(Grant),
    /// A message written in a conversation, with no chord.
    Chatted(Chat),
}

#[derive(PartialEq)]
pub(crate) enum Effect {
    Take(GestureId),
    StartSpeech(GestureId),
    StopSpeech,
    StartTyping(GestureId),
    WatchPointer(GestureId),
    StopPointer,
    After(GestureId, Wait, Duration),
    /// The sealed prompt numbered so, mark at the given index, waiting on
    /// its region cut out.
    Crop(u64, usize, Arc<Image>, Region),
    Play(Moment),
    OpenSettings(Permission),
    /// A prompt, by the number it sealed under.
    Prompt(u64, Prompt),
}

/// `Prompt`'s kinds and lengths, never its content: it may hold a person's
/// words, their screen as base64, or a window's title. Every other variant
/// derived `Debug` until this one needed to leave its payload out, so it is
/// hand-written for the whole enum rather than only for `Prompt`.
impl fmt::Debug for Effect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Take(id) => f.debug_tuple("Take").field(id).finish(),
            Self::StartSpeech(id) => f.debug_tuple("StartSpeech").field(id).finish(),
            Self::StopSpeech => write!(f, "StopSpeech"),
            Self::StartTyping(id) => f.debug_tuple("StartTyping").field(id).finish(),
            Self::WatchPointer(id) => f.debug_tuple("WatchPointer").field(id).finish(),
            Self::StopPointer => write!(f, "StopPointer"),
            Self::After(id, wait, duration) => f
                .debug_tuple("After")
                .field(id)
                .field(wait)
                .field(duration)
                .finish(),
            Self::Crop(seq, mark, image, region) => f
                .debug_tuple("Crop")
                .field(seq)
                .field(mark)
                .field(image)
                .field(region)
                .finish(),
            Self::Play(moment) => f.debug_tuple("Play").field(moment).finish(),
            Self::OpenSettings(permission) => {
                f.debug_tuple("OpenSettings").field(permission).finish()
            }
            Self::Prompt(seq, prompt) => f
                .debug_tuple("Prompt")
                .field(seq)
                .field(&prompt.to)
                .field(&prompt.blocks.iter().map(block_kind).collect::<Vec<_>>())
                .finish(),
        }
    }
}

/// A block's kind and length, never what it carries.
fn block_kind(block: &ContentBlock) -> String {
    match block {
        ContentBlock::Text(t) => format!("Text({} chars)", t.text.chars().count()),
        ContentBlock::Image(i) => format!("Image({} bytes, {})", i.data.len(), i.mime_type),
        ContentBlock::Audio(a) => format!("Audio({} bytes, {})", a.data.len(), a.mime_type),
        ContentBlock::ResourceLink(_) => "ResourceLink".to_owned(),
        ContentBlock::Resource(_) => "Resource".to_owned(),
        _ => "ContentBlock".to_owned(),
    }
}

/// Where Prompt Builder is. Each phase holds only what it has, so a prompt
/// without a snapshot, or words for a gesture not open, cannot be built
/// (`prompt-builder/docs/conventions.md`, Writing).
#[derive(Debug, Default)]
pub(crate) struct State {
    last: u64,
    pub(crate) phase: Phase,
    /// What the listening panel says after a spoken gesture, for a moment.
    pub(crate) told: Told,
    pub(crate) lacking: Lacking,
    /// Sealed prompts not yet handed on, oldest first: one waiting on its
    /// crop holds back every later one, so they leave in the order sealed.
    pending: VecDeque<Pending>,
    sealed: u64,
}

#[derive(Debug, Default)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Spoken(Spoken),
    Written(Written),
}

#[derive(Debug)]
pub(crate) enum Spoken {
    /// Pressed; the capture is in flight and speech is gathered.
    Armed {
        id: GestureId,
        near: Point<DisplayPoints>,
        words: Option<NonEmptyText>,
        level: Loudness,
        /// Speech ended itself with these words before the capture landed.
        ended: bool,
    },
    /// The capture landed and the chord is held.
    Held {
        id: GestureId,
        near: Point<DisplayPoints>,
        snapshot: Snapshot,
        words: Option<NonEmptyText>,
        level: Loudness,
        drawn: Drawn,
    },
    /// Let go; waiting for `Final`.
    Released {
        id: GestureId,
        near: Point<DisplayPoints>,
        snapshot: Snapshot,
        words: Option<NonEmptyText>,
        drawn: Drawn,
    },
}

#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "one phase is held at a time and moved, never copied or collected"
)]
pub(crate) enum Written {
    Armed {
        id: GestureId,
        typing: Before,
    },
    Ready {
        id: GestureId,
        snapshot: Snapshot,
        drawn: Drawn,
        typing: Typing,
    },
}

/// The field before the capture lands.
#[derive(Debug)]
pub(crate) enum Before {
    /// The chord is still held: nothing can be typed under a chord of
    /// modifiers.
    Held,
    Open(Text),
    Sent(NonEmptyText),
}

/// The field once the capture has landed. Sending seals, so there is no
/// `Sent` here.
#[derive(Debug)]
pub(crate) enum Typing {
    Held,
    Open(Text),
}

#[derive(Debug, Default)]
pub(crate) enum Told {
    #[default]
    Nothing,
    Heard {
        id: GestureId,
        words: NonEmptyText,
        near: Point<DisplayPoints>,
    },
    NothingSaid {
        id: GestureId,
        near: Point<DisplayPoints>,
    },
    NotSent {
        id: GestureId,
        near: Point<DisplayPoints>,
    },
    /// The gesture stopped for a reason other than silence or an unresolved
    /// wait, and the person is told which.
    Stopped {
        id: GestureId,
        near: Point<DisplayPoints>,
        why: Stopped,
    },
}

impl Told {
    const fn id(&self) -> Option<GestureId> {
        match self {
            Self::Nothing => None,
            Self::Heard { id, .. }
            | Self::NothingSaid { id, .. }
            | Self::NotSent { id, .. }
            | Self::Stopped { id, .. } => Some(*id),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lacking {
    pub(crate) capture: bool,
    pub(crate) chord: bool,
    /// How many times a permission was found lacking. Each is told: a
    /// person who put the last card away is still told the next time
    /// (`prompt-builder/docs/design.md` §2, Nothing empty is sent).
    pub(crate) found: u64,
}

/// A sealed prompt waiting to be handed on, with a crop for each of its
/// marks; a message from the chat has none to wait for.
#[derive(Debug)]
struct Pending {
    seq: u64,
    sealed: Sealed,
    crops: Vec<CropState>,
}

#[derive(Debug, Clone)]
enum CropState {
    Waiting,
    Done(Option<Image>),
}

impl State {
    const fn current(&self) -> Option<GestureId> {
        match &self.phase {
            Phase::Idle => None,
            Phase::Spoken(
                Spoken::Armed { id, .. } | Spoken::Held { id, .. } | Spoken::Released { id, .. },
            )
            | Phase::Written(Written::Armed { id, .. } | Written::Ready { id, .. }) => Some(*id),
        }
    }
}

pub(crate) fn step(state: &mut State, input: Input) -> Vec<Effect> {
    let current = state.current();
    match input {
        Input::Press(Press::Down(source, near)) => down(state, source, near),
        Input::Press(Press::Up) => up(state),
        Input::Press(Press::Cancel) => cancel(state),
        Input::Press(Press::Lost) => lost(state),
        Input::Taken(id, taken) if current == Some(id) => took(state, taken),
        Input::Heard(id, heard) if current == Some(id) => hear(state, heard),
        Input::Moved(id, at, tick) if current == Some(id) => {
            moved(state, at, tick);
            Vec::new()
        }
        Input::Elapsed(id, Wait::Final) if current == Some(id) => waited(state),
        Input::Elapsed(id, Wait::Shown) => {
            if state.told.id() == Some(id) {
                state.told = Told::Nothing;
            }
            Vec::new()
        }
        Input::Typed(id, typed) if current == Some(id) => type_in(state, typed),
        Input::Cropped(seq, mark, image) => cropped(state, seq, mark, image),
        Input::Grant(Grant::OpenSettings(permission)) => vec![Effect::OpenSettings(permission)],
        Input::Chatted(chat) => chatted(state, chat),
        // Reported for a gesture that is gone: it belongs to nothing.
        Input::Taken(..)
        | Input::Heard(..)
        | Input::Moved(..)
        | Input::Elapsed(_, Wait::Final)
        | Input::Typed(..) => Vec::new(),
    }
}

fn down(state: &mut State, source: Source, near: Point<DisplayPoints>) -> Vec<Effect> {
    let mut effects = abandon(state);
    state.last += 1;
    let id = GestureId(state.last);
    // A press is the chord working.
    state.lacking.chord = false;
    effects.push(Effect::Take(id));
    match source {
        Source::Spoken => {
            state.phase = Phase::Spoken(Spoken::Armed {
                id,
                near,
                words: None,
                level: Loudness::SILENCE,
                ended: false,
            });
            effects.push(Effect::StartSpeech(id));
        }
        Source::Written => {
            state.phase = Phase::Written(Written::Armed {
                id,
                typing: Before::Held,
            });
            effects.push(Effect::StartTyping(id));
        }
    }
    effects.push(Effect::Play(Moment::Armed));
    effects
}

/// Stops what runs and forgets the gesture. The screens follow from the
/// state: the panel, the field and the drawing all go.
fn abandon(state: &mut State) -> Vec<Effect> {
    state.told = Told::Nothing;
    match std::mem::take(&mut state.phase) {
        Phase::Spoken(Spoken::Armed { ended: false, .. }) => vec![Effect::StopSpeech],
        Phase::Spoken(Spoken::Held { .. }) => vec![Effect::StopSpeech, Effect::StopPointer],
        Phase::Written(Written::Ready {
            typing: Typing::Held,
            ..
        }) => vec![Effect::StopPointer],
        Phase::Idle
        | Phase::Spoken(Spoken::Armed { ended: true, .. } | Spoken::Released { .. })
        | Phase::Written(_) => Vec::new(),
    }
}

/// A spoken gesture stopped for a reason other than silence or an
/// unresolved wait: told at once, gone after `Wait::Shown`, as `not_sent`
/// is (`prompt-builder/docs/design.md` §2, Nothing empty is sent).
fn stopped(
    state: &mut State,
    id: GestureId,
    near: Point<DisplayPoints>,
    why: Stopped,
) -> Vec<Effect> {
    state.told = Told::Stopped { id, near, why };
    vec![Effect::After(id, Wait::Shown, NOT_SENT_FOR)]
}

/// Another chord took over. A spoken gesture still in flight is told why;
/// everything else — a written gesture, or one already released — is
/// abandoned exactly as `Cancel` always has (`chord`).
fn cancel(state: &mut State) -> Vec<Effect> {
    let told = match &state.phase {
        Phase::Spoken(Spoken::Armed { id, near, .. } | Spoken::Held { id, near, .. }) => {
            Some((*id, *near))
        }
        _ => None,
    };
    let mut effects = abandon(state);
    if let Some((id, near)) = told {
        effects.extend(stopped(state, id, near, Stopped::Cancelled));
    }
    effects
}

fn up(state: &mut State) -> Vec<Effect> {
    match std::mem::take(&mut state.phase) {
        // Released before its capture landed: abandoned, and told if
        // anything had been heard.
        phase @ Phase::Spoken(Spoken::Armed { .. }) => {
            let heard = match &phase {
                Phase::Spoken(Spoken::Armed {
                    id,
                    near,
                    words: Some(_),
                    ..
                }) => Some((*id, *near)),
                _ => None,
            };
            state.phase = phase;
            let mut effects = abandon(state);
            if let Some((id, near)) = heard {
                effects.extend(not_sent(state, id, near));
            }
            effects
        }
        Phase::Spoken(Spoken::Held {
            id,
            near,
            snapshot,
            words,
            drawn,
            ..
        }) => {
            state.phase = Phase::Spoken(Spoken::Released {
                id,
                near,
                snapshot,
                words,
                drawn,
            });
            vec![
                Effect::StopSpeech,
                Effect::StopPointer,
                Effect::After(id, Wait::Final, FINAL_WAIT),
            ]
        }
        Phase::Written(Written::Armed {
            id,
            typing: Before::Held,
        }) => {
            state.phase = Phase::Written(Written::Armed {
                id,
                typing: Before::Open(Text::default()),
            });
            Vec::new()
        }
        Phase::Written(Written::Ready {
            id,
            snapshot,
            drawn,
            typing: Typing::Held,
        }) => {
            state.phase = Phase::Written(Written::Ready {
                id,
                snapshot,
                drawn,
                typing: Typing::Open(Text::default()),
            });
            vec![Effect::StopPointer]
        }
        other => {
            state.phase = other;
            Vec::new()
        }
    }
}

fn lost(state: &mut State) -> Vec<Effect> {
    state.lacking.chord = true;
    state.lacking.found += 1;
    match &state.phase {
        Phase::Spoken(Spoken::Armed { .. } | Spoken::Held { .. }) => abandon(state),
        // A written gesture waits on the person, not the chord.
        Phase::Written(_) => up(state),
        // Released: it waits only on its words.
        Phase::Idle | Phase::Spoken(Spoken::Released { .. }) => Vec::new(),
    }
}

fn took(state: &mut State, taken: Taken) -> Vec<Effect> {
    match taken {
        Taken::Ready(snapshot) => ready(state, *snapshot),
        Taken::Refused => {
            state.lacking.capture = true;
            state.lacking.found += 1;
            abandon(state)
        }
        Taken::Unavailable => unavailable(state),
    }
}

/// The capture could not be made. A spoken gesture is told why and ends,
/// as any other reason nothing is sent; a written one needed no screen for
/// the words already typed, so they are kept, in an open field, rather
/// than lost to a capture that will never land.
fn unavailable(state: &mut State) -> Vec<Effect> {
    if let Phase::Written(Written::Armed {
        typing: Before::Open(_) | Before::Sent(_),
        ..
    }) = &state.phase
    {
        let Phase::Written(Written::Armed { id, typing }) = std::mem::take(&mut state.phase) else {
            unreachable!("matched above")
        };
        let text = match typing {
            Before::Open(text) => text,
            Before::Sent(words) => Text::from(&words),
            Before::Held => unreachable!("matched above"),
        };
        state.phase = Phase::Written(Written::Armed {
            id,
            typing: Before::Open(text),
        });
        return Vec::new();
    }
    let told = match &state.phase {
        Phase::Spoken(Spoken::Armed { id, near, .. } | Spoken::Held { id, near, .. }) => {
            Some((*id, *near))
        }
        _ => None,
    };
    let mut effects = abandon(state);
    if let Some((id, near)) = told {
        effects.extend(stopped(state, id, near, Stopped::Unavailable));
    }
    effects
}

fn ready(state: &mut State, snapshot: Snapshot) -> Vec<Effect> {
    state.lacking.capture = false;
    match std::mem::take(&mut state.phase) {
        Phase::Spoken(Spoken::Armed {
            id,
            near,
            words: Some(words),
            ended: true,
            ..
        }) => seal_spoken(state, id, near, snapshot, words, Vec::new()),
        Phase::Spoken(Spoken::Armed {
            id,
            near,
            words,
            level,
            ..
        }) => {
            state.phase = Phase::Spoken(Spoken::Held {
                id,
                near,
                snapshot,
                words,
                level,
                drawn: Drawn::default(),
            });
            vec![Effect::WatchPointer(id)]
        }
        Phase::Written(Written::Armed {
            id,
            typing: Before::Held,
        }) => {
            state.phase = Phase::Written(Written::Ready {
                id,
                snapshot,
                drawn: Drawn::default(),
                typing: Typing::Held,
            });
            vec![Effect::WatchPointer(id)]
        }
        Phase::Written(Written::Armed {
            id,
            typing: Before::Open(text),
        }) => {
            state.phase = Phase::Written(Written::Ready {
                id,
                snapshot,
                drawn: Drawn::default(),
                typing: Typing::Open(text),
            });
            Vec::new()
        }
        Phase::Written(Written::Armed {
            typing: Before::Sent(words),
            ..
        }) => seal(state, snapshot, words, Vec::new()),
        other => {
            state.phase = other;
            Vec::new()
        }
    }
}

fn hear(state: &mut State, heard: Heard) -> Vec<Effect> {
    match heard {
        Heard::Words(text) => {
            if let Phase::Spoken(
                Spoken::Armed { words, .. }
                | Spoken::Held { words, .. }
                | Spoken::Released { words, .. },
            ) = &mut state.phase
            {
                // Whole, and replacing: each `Words` is all that was heard.
                *words = NonEmptyText::new(text.as_str());
            }
            Vec::new()
        }
        Heard::Level(loudness) => {
            if let Phase::Spoken(Spoken::Armed { level, .. } | Spoken::Held { level, .. }) =
                &mut state.phase
            {
                *level = loudness;
            }
            Vec::new()
        }
        Heard::Final(text) => finished(state, text.and_then(|t| NonEmptyText::new(t.as_str()))),
        Heard::GaveUp if matches!(state.phase, Phase::Spoken(Spoken::Released { .. })) => {
            let Phase::Spoken(Spoken::Released { id, near, .. }) = std::mem::take(&mut state.phase)
            else {
                unreachable!("matched above")
            };
            not_sent(state, id, near)
        }
        Heard::GaveUp if matches!(state.phase, Phase::Spoken(Spoken::Held { .. })) => {
            let Phase::Spoken(Spoken::Held { id, near, .. }) = &state.phase else {
                unreachable!("matched above")
            };
            let (id, near) = (*id, *near);
            // Speech stopped itself; stopping it again would be a second stop.
            let mut effects = abandon(state);
            effects.retain(|e| *e != Effect::StopSpeech);
            effects.extend(stopped(state, id, near, Stopped::GaveUp));
            effects
        }
        Heard::GaveUp if matches!(state.phase, Phase::Spoken(_)) => {
            // Speech stopped itself; stopping it again would be a second stop.
            let mut effects = abandon(state);
            effects.retain(|e| *e != Effect::StopSpeech);
            effects
        }
        Heard::GaveUp => Vec::new(),
    }
}

fn finished(state: &mut State, words: Option<NonEmptyText>) -> Vec<Effect> {
    match (std::mem::take(&mut state.phase), words) {
        (
            Phase::Spoken(Spoken::Armed {
                id, near, level, ..
            }),
            Some(words),
        ) => {
            state.phase = Phase::Spoken(Spoken::Armed {
                id,
                near,
                words: Some(words),
                level,
                ended: true,
            });
            Vec::new()
        }
        (
            Phase::Spoken(Spoken::Armed { id, near, .. } | Spoken::Released { id, near, .. }),
            None,
        ) => nothing_said(state, id, near),
        // The longest utterance ends itself with the chord still held.
        (
            Phase::Spoken(Spoken::Held {
                id,
                near,
                snapshot,
                drawn,
                ..
            }),
            words,
        ) => {
            let mut effects = vec![Effect::StopPointer];
            effects.extend(match words {
                Some(words) => seal_spoken(state, id, near, snapshot, words, drawn.marks()),
                None => nothing_said(state, id, near),
            });
            effects
        }
        (
            Phase::Spoken(Spoken::Released {
                id,
                near,
                snapshot,
                drawn,
                ..
            }),
            Some(words),
        ) => seal_spoken(state, id, near, snapshot, words, drawn.marks()),
        (other, _) => {
            state.phase = other;
            Vec::new()
        }
    }
}

fn waited(state: &mut State) -> Vec<Effect> {
    match std::mem::take(&mut state.phase) {
        Phase::Spoken(Spoken::Released { id, near, .. }) => not_sent(state, id, near),
        other => {
            state.phase = other;
            Vec::new()
        }
    }
}

fn nothing_said(state: &mut State, id: GestureId, near: Point<DisplayPoints>) -> Vec<Effect> {
    state.phase = Phase::Idle;
    state.told = Told::NothingSaid { id, near };
    vec![Effect::After(id, Wait::Shown, NOTHING_SAID_FOR)]
}

/// The last words never came: nothing is sent, and the person is told so.
fn not_sent(state: &mut State, id: GestureId, near: Point<DisplayPoints>) -> Vec<Effect> {
    state.phase = Phase::Idle;
    state.told = Told::NotSent { id, near };
    vec![Effect::After(id, Wait::Shown, NOT_SENT_FOR)]
}

fn moved(state: &mut State, at: Point<DisplayPoints>, tick: u64) {
    if let Phase::Spoken(Spoken::Held {
        snapshot,
        drawn,
        words,
        ..
    }) = &mut state.phase
    {
        let speech = words.as_ref().map_or("", NonEmptyText::as_str);
        drawn.moved(snapshot.pointer_screen(), at, tick, speech);
    } else if let Phase::Written(Written::Ready {
        snapshot,
        drawn,
        typing: Typing::Held,
        ..
    }) = &mut state.phase
    {
        drawn.moved(snapshot.pointer_screen(), at, tick, "");
    }
}

fn type_in(state: &mut State, typed: Typed) -> Vec<Effect> {
    match typed {
        Typed::Changed(text) => {
            if let Phase::Written(
                Written::Armed {
                    typing: Before::Open(field),
                    ..
                }
                | Written::Ready {
                    typing: Typing::Open(field),
                    ..
                },
            ) = &mut state.phase
            {
                *field = text;
            }
            Vec::new()
        }
        Typed::Sent(text) => sent(state, NonEmptyText::new(text.as_str())),
        Typed::GaveUp if matches!(state.phase, Phase::Written(_)) => abandon(state),
        Typed::GaveUp => Vec::new(),
    }
}

fn sent(state: &mut State, words: Option<NonEmptyText>) -> Vec<Effect> {
    match (std::mem::take(&mut state.phase), words) {
        (
            Phase::Written(Written::Armed {
                id,
                typing: Before::Open(_),
            }),
            Some(words),
        ) => {
            state.phase = Phase::Written(Written::Armed {
                id,
                typing: Before::Sent(words),
            });
            Vec::new()
        }
        (
            Phase::Written(Written::Ready {
                snapshot,
                drawn,
                typing: Typing::Open(_),
                ..
            }),
            Some(words),
        ) => seal(state, snapshot, words, drawn.marks()),
        (
            phase @ Phase::Written(
                Written::Armed {
                    typing: Before::Open(_),
                    ..
                }
                | Written::Ready {
                    typing: Typing::Open(_),
                    ..
                },
            ),
            None,
        ) => {
            state.phase = phase;
            abandon(state)
        }
        (other, _) => {
            state.phase = other;
            Vec::new()
        }
    }
}

fn seal_spoken(
    state: &mut State,
    id: GestureId,
    near: Point<DisplayPoints>,
    snapshot: Snapshot,
    words: NonEmptyText,
    marks: Vec<Mark>,
) -> Vec<Effect> {
    state.told = Told::Heard {
        id,
        words: words.clone(),
        near,
    };
    let mut effects = vec![Effect::After(id, Wait::Shown, HEARD_FOR)];
    effects.extend(seal(state, snapshot, words, marks));
    effects
}

/// The one place a gesture becomes a `Sealed`.
fn seal(
    state: &mut State,
    snapshot: Snapshot,
    words: NonEmptyText,
    marks: Vec<Mark>,
) -> Vec<Effect> {
    state.phase = Phase::Idle;
    state.sealed += 1;
    let seq = state.sealed;
    let mut effects = vec![Effect::Play(Moment::Sealed)];

    if marks.is_empty() {
        state.pending.push_back(Pending {
            seq,
            sealed: Sealed::gesture(snapshot, words, Vec::new()),
            crops: Vec::new(),
        });
        effects.extend(deliver(state));
    } else {
        let image = Arc::clone(&snapshot.pointer_screen().image);
        let crop_effects: Vec<_> = marks
            .iter()
            .enumerate()
            .map(|(i, mark)| {
                let region = drawing::region(&mark.strokes, image.size);
                Effect::Crop(seq, i, Arc::clone(&image), region)
            })
            .collect();
        let crops = vec![CropState::Waiting; marks.len()];
        state.pending.push_back(Pending {
            seq,
            sealed: Sealed::gesture(snapshot, words, marks),
            crops,
        });
        effects.extend(crop_effects);
    }
    effects
}

/// The one place a message from the chat becomes a `Sealed`: its words
/// alone, for the session it was written in, behind any gesture still
/// waiting on its crops, and touching no gesture in flight. Whitespace
/// alone is not a message, and sends nothing.
fn chatted(state: &mut State, chat: Chat) -> Vec<Effect> {
    let Some(words) = NonEmptyText::new(chat.text.as_str()) else {
        return Vec::new();
    };
    state.sealed += 1;
    state.pending.push_back(Pending {
        seq: state.sealed,
        sealed: Sealed::chat(chat.session, words),
        crops: Vec::new(),
    });
    deliver(state)
}

fn cropped(state: &mut State, seq: u64, mark: usize, image: Option<Image>) -> Vec<Effect> {
    if let Some(pending) = state.pending.iter_mut().find(|p| p.seq == seq)
        && let Some(crop @ CropState::Waiting) = pending.crops.get_mut(mark)
    {
        *crop = CropState::Done(image);
    }
    deliver(state)
}

fn deliver(state: &mut State) -> Vec<Effect> {
    let mut effects = Vec::new();
    while state
        .pending
        .front()
        .is_some_and(|p| p.crops.iter().all(|c| matches!(c, CropState::Done(_))))
    {
        let Some(Pending { seq, sealed, crops }) = state.pending.pop_front() else {
            break;
        };
        let cropped: Vec<Option<Image>> = crops
            .into_iter()
            .map(|c| match c {
                CropState::Done(img) => img,
                CropState::Waiting => unreachable!("all crops are done"),
            })
            .collect();
        effects.push(Effect::Prompt(
            seq,
            Prompt {
                to: sealed.to(),
                blocks: prompt::prompt(&sealed, &cropped),
            },
        ));
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::{
        ContentBlock, Effect, GestureId, Grant, Heard, Input, Moment, NonEmptyText, Permission,
        Phase, Press, Spoken, Taken, Told, Typed, Typing, Wait, Written, step,
    };
    use crate::contract::Source::{Spoken as S, Written as W};
    use crate::fixtures::{
        NEAR, down, first_screen, last, moved, moved_at, prompts, ready, run, sent, spoken, typed,
        up, words,
    };

    /// `Effect::Prompt` used to derive `Debug` over `Vec<ContentBlock>`,
    /// which would print a person's words whole and a screen as its base64
    /// bytes — everything `Image`'s own hand-written `Debug` exists to keep
    /// out, reached the moment an `Effect` is logged rather than an
    /// `Image` directly.
    #[test]
    fn effect_debugs_a_prompt_by_kind_and_length_never_the_words_or_the_screen() {
        use agent_client_protocol_schema::v1::ImageContent;

        let secret = "only the agent should ever read this";
        let screen = "c2VjcmV0LXNjcmVlbi1ieXRlcw==";
        let blocks = vec![
            ContentBlock::from(secret),
            ContentBlock::Image(ImageContent::new(screen, "image/png")),
        ];
        let prompt = crate::contract::Prompt {
            to: crate::contract::To::Current,
            blocks,
        };
        let debugged = format!("{:?}", Effect::Prompt(1, prompt));
        assert!(!debugged.contains(secret), "{debugged}");
        assert!(!debugged.contains(screen), "{debugged}");
        assert!(debugged.contains("Text("), "{debugged}");
        assert!(debugged.contains("Image("), "{debugged}");
    }

    // ── moment ───────────────────────────────────────────────────────────
    #[test]
    fn moment_the_moment_is_taken_once_on_the_down_edge() {
        let (_, effects) = run(spoken(1, 1, "what is this"));
        let takes: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Take(_)))
            .collect();
        assert_eq!(takes, [&Effect::Take(GestureId::nth(1))]);
    }

    #[test]
    fn moment_a_capture_for_a_replaced_gesture_is_dropped() {
        let (_, effects) = run([
            down(S),
            down(S),
            ready(1, 1),
            ready(2, 2),
            words(2, "this"),
            up(),
            last(2, Some("this")),
        ]);
        let p = prompts(&effects);
        assert_eq!(p.len(), 1);
        assert_eq!(
            first_screen(p[0]),
            "Ag==",
            "the first press's capture reached the second"
        );
    }

    #[test]
    fn moment_words_for_a_replaced_gesture_are_dropped() {
        let (_, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "stale"),
            down(S),
            ready(2, 2),
            last(1, Some("stale")),
            up(),
            last(2, None),
        ]);
        assert!(
            prompts(&effects).is_empty(),
            "a replaced gesture's words sealed the next"
        );
    }

    #[test]
    fn moment_a_pointer_move_for_a_replaced_gesture_is_not_drawn() {
        let (state, _) = run([
            down(S),
            ready(1, 1),
            down(S),
            ready(2, 2),
            moved(1, 100, 100),
            moved(1, 400, 400),
        ]);
        let Phase::Spoken(Spoken::Held { drawn, .. }) = &state.phase else {
            panic!("held")
        };
        assert!(!drawn.is_meant());
    }

    // ── chord ────────────────────────────────────────────────────────────
    #[test]
    fn chord_a_press_abandons_what_is_in_flight_and_takes_a_new_moment() {
        let (_, effects) = run([down(S), ready(1, 1), down(S)]);
        assert_eq!(
            effects,
            [
                Effect::Take(GestureId::nth(1)),
                Effect::StartSpeech(GestureId::nth(1)),
                Effect::Play(Moment::Armed),
                Effect::WatchPointer(GestureId::nth(1)),
                Effect::StopSpeech,
                Effect::StopPointer,
                Effect::Take(GestureId::nth(2)),
                Effect::StartSpeech(GestureId::nth(2)),
                Effect::Play(Moment::Armed),
            ]
        );
    }

    /// A capture that could not be made abandons the gesture: nothing is
    /// sent (`prompt-builder/docs/design.md` §3, `Unavailable`).
    #[test]
    fn chord_an_unavailable_capture_abandons() {
        let (state, effects) = run([
            down(S),
            words(1, "x"),
            Input::Taken(GestureId::nth(1), Taken::Unavailable),
            last(1, Some("x")),
        ]);
        assert!(matches!(state.phase, Phase::Idle));
        assert!(prompts(&effects).is_empty());
        assert!(effects.contains(&Effect::StopSpeech));
    }

    /// Words heard before the capture lands are kept (§3, `Ready`).
    #[test]
    fn moment_words_heard_before_the_capture_lands_are_kept() {
        let (state, _) = run([down(S), words(1, "early"), ready(1, 1)]);
        let Phase::Spoken(Spoken::Held { words, .. }) = &state.phase else {
            panic!("held")
        };
        assert_eq!(words.as_ref().map(NonEmptyText::as_str), Some("early"));
    }

    /// The longest utterance ends itself with the chord still held: its
    /// words are sent, and the drawing stops (§3, `Final` with words while
    /// held).
    #[test]
    fn sealed_final_words_while_held_seal_and_stop_the_pointer() {
        let (state, effects) = run([down(S), ready(1, 1), last(1, Some("long"))]);
        assert!(matches!(state.phase, Phase::Idle));
        assert_eq!(prompts(&effects).len(), 1);
        assert!(effects.contains(&Effect::StopPointer));
    }

    #[test]
    fn chord_cancel_abandons() {
        let (state, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "x"),
            Input::Press(Press::Cancel),
            last(1, Some("x")),
        ]);
        assert!(matches!(state.phase, Phase::Idle));
        assert!(prompts(&effects).is_empty());
    }

    #[test]
    fn chord_speech_giving_up_abandons_without_stopping_it_again() {
        let (state, effects) = run([
            down(S),
            ready(1, 1),
            Input::Heard(GestureId::nth(1), Heard::GaveUp),
        ]);
        assert!(matches!(state.phase, Phase::Idle));
        assert_eq!(
            effects.iter().filter(|e| **e == Effect::StopSpeech).count(),
            0
        );
    }

    #[test]
    fn chord_typing_given_up_abandons() {
        let (state, _) = run([
            down(W),
            ready(1, 1),
            up(),
            typed(1, "half"),
            Input::Typed(GestureId::nth(1), Typed::GaveUp),
        ]);
        assert!(matches!(state.phase, Phase::Idle));
    }

    #[test]
    fn chord_a_spoken_chord_released_before_its_capture_lands_abandons() {
        let (state, effects) = run([down(S), up(), ready(1, 1), last(1, Some("x"))]);
        assert!(matches!(state.phase, Phase::Idle));
        assert!(prompts(&effects).is_empty());
    }

    /// Released before the capture landed, with words already heard: the
    /// gesture is abandoned (§2, The chord means now), and the person is told.
    #[test]
    fn sealed_words_heard_before_a_release_that_beat_the_capture_are_told_not_sent() {
        let (state, effects) = run([down(S), words(1, "x"), up(), ready(1, 1)]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.told, Told::NotSent { near, .. } if near == NEAR));
    }

    /// The same, but the words were already finalized (`Final` arrived
    /// while still armed) rather than merely heard so far: speech has
    /// already stopped itself, so no second `StopSpeech` is emitted.
    #[test]
    fn sealed_words_heard_and_finalized_before_a_release_that_beat_the_capture_are_told_not_sent() {
        let (state, effects) = run([down(S), last(1, Some("x")), up()]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.told, Told::NotSent { near, .. } if near == NEAR));
        assert_eq!(
            effects.iter().filter(|e| **e == Effect::StopSpeech).count(),
            0,
            "speech already stopped itself"
        );
    }

    /// A tap says nothing: no words, nothing to tell.
    #[test]
    fn chord_a_tap_released_before_its_capture_shows_nothing() {
        let (state, _) = run([down(S), up()]);
        assert!(matches!(state.told, Told::Nothing));
    }

    #[test]
    fn chord_a_lost_chord_abandons_a_held_spoken_gesture_and_lets_a_written_one_go() {
        let (spoken, _) = run([down(S), ready(1, 1), Input::Press(Press::Lost)]);
        assert!(matches!(spoken.phase, Phase::Idle));
        let (written, _) = run([down(W), ready(1, 1), Input::Press(Press::Lost)]);
        assert!(matches!(
            written.phase,
            Phase::Written(Written::Ready {
                typing: Typing::Open(_),
                ..
            })
        ));
        assert!(spoken.lacking.chord && written.lacking.chord);
    }

    #[test]
    fn chord_a_lost_chord_after_the_release_keeps_the_question() {
        let (_, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "x"),
            up(),
            Input::Press(Press::Lost),
            last(1, Some("x")),
        ]);
        assert_eq!(prompts(&effects).len(), 1);
    }

    // ── sealed ───────────────────────────────────────────────────────────
    #[test]
    fn sealed_a_release_then_final_words_hand_on_one_prompt() {
        let (state, effects) = run(spoken(1, 1, "what is this"));
        assert_eq!(prompts(&effects).len(), 1);
        assert!(effects.contains(&Effect::Play(Moment::Sealed)));
        assert!(
            matches!(&state.told, Told::Heard { words, near, .. }
                if words.as_str() == "what is this" && *near == NEAR),
            "the words sent are not told beside the pointer"
        );
    }

    #[test]
    fn sealed_a_final_with_no_words_sends_nothing_and_says_so() {
        let (state, effects) = run([down(S), ready(1, 1), words(1, "x"), up(), last(1, None)]);
        assert!(prompts(&effects).is_empty());
        assert!(!effects.contains(&Effect::Play(Moment::Sealed)));
        assert!(matches!(state.told, Told::NothingSaid { near, .. } if near == NEAR));
    }

    #[test]
    fn sealed_the_wait_running_out_sends_nothing_and_says_it_was_not_sent() {
        let (state, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "x"),
            up(),
            Input::Elapsed(GestureId::nth(1), Wait::Final),
        ]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.told, Told::NotSent { near, .. } if near == NEAR));
    }

    #[test]
    fn sealed_a_final_after_the_wait_ran_out_sends_nothing() {
        let (state, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "x"),
            up(),
            Input::Elapsed(GestureId::nth(1), Wait::Final),
            last(1, Some("x")),
        ]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.told, Told::NotSent { .. }));
    }

    /// A failed last pass after the release is told, as the wait running
    /// out is.
    #[test]
    fn sealed_speech_giving_up_after_the_release_says_not_sent() {
        let (state, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "x"),
            up(),
            Input::Heard(GestureId::nth(1), Heard::GaveUp),
        ]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.phase, Phase::Idle));
        assert!(matches!(state.told, Told::NotSent { .. }));
    }

    #[test]
    fn sealed_a_refused_capture_sends_nothing_and_capture_is_lacking() {
        let (state, effects) = run([
            down(S),
            Input::Taken(GestureId::nth(1), Taken::Refused),
            words(1, "x"),
            last(1, Some("x")),
        ]);
        assert!(prompts(&effects).is_empty());
        assert!(state.lacking.capture);
        let (state, _) = run([
            down(S),
            Input::Taken(GestureId::nth(1), Taken::Refused),
            down(S),
            ready(2, 2),
        ]);
        assert!(
            !state.lacking.capture,
            "a capture landed; nothing is lacking"
        );
    }

    #[test]
    fn sealed_words_sent_before_the_capture_lands_seal_when_it_does() {
        let (_, effects) = run([down(W), up(), typed(1, "why"), sent(1, "why"), ready(1, 1)]);
        assert_eq!(prompts(&effects).len(), 1);
    }

    #[test]
    fn sealed_a_written_gesture_sent_blank_sends_nothing_and_closes_the_field() {
        let (state, effects) = run([down(W), ready(1, 1), up(), typed(1, "  "), sent(1, "  ")]);
        assert!(prompts(&effects).is_empty());
        assert!(matches!(state.phase, Phase::Idle));
    }

    #[test]
    fn sealed_prompts_are_handed_on_in_the_order_they_sealed() {
        let mut inputs = vec![
            down(S),
            ready(1, 1),
            moved(1, 100, 100),
            moved(1, 400, 400),
            words(1, "first"),
            up(),
            last(1, Some("first")),
        ];
        inputs.extend(spoken(2, 2, "second"));
        let (mut state, effects) = run(inputs);
        assert!(
            prompts(&effects).is_empty(),
            "the second overtook the first's crop"
        );
        let late = step(
            &mut state,
            Input::Cropped(1, 0, Some((*crate::fixtures::image(9, 5, 5)).clone())),
        );
        let p = prompts(&late);
        assert_eq!(p.len(), 2);
        assert_eq!(first_screen(p[0]), "AQ==");
        assert_eq!(first_screen(p[1]), "Ag==");
    }

    /// Through the real wiring — `Input::Moved`'s own tick, not a fixture
    /// that fakes gaps by constructing `Mark`s directly — a pause past
    /// `MARK_GAP` between two on-screen moves still seals as two marks,
    /// one crop requested per mark.
    #[test]
    fn sealed_a_pause_past_mark_gap_seals_as_two_marks_each_with_its_own_crop() {
        use crate::drawing::MARK_GAP;

        let (_, effects) = run([
            down(S),
            ready(1, 1),
            moved_at(1, 100, 100, 0),
            moved_at(1, 200, 200, 10),
            words(1, "this"),
            moved_at(1, 600, 600, 10 + MARK_GAP + 1),
            moved_at(1, 700, 700, 20 + MARK_GAP + 1),
            words(1, "this and that"),
            up(),
            last(1, Some("this and that")),
        ]);
        let crops: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Crop(..)))
            .collect();
        assert_eq!(crops.len(), 2, "one crop per mark: {effects:?}");
        assert!(
            matches!(crops[0], Effect::Crop(_, 0, ..))
                && matches!(crops[1], Effect::Crop(_, 1, ..)),
            "crops are numbered by mark: {crops:?}"
        );
    }

    fn chatted(said: &str) -> Input {
        Input::Chatted(crate::contract::Chat {
            session: crate::contract::SessionId::new("s1"),
            text: crate::contract::Text::new(said),
        })
    }

    /// A message from the chat waits behind a gesture still waiting on its
    /// crop, so prompts reach the agent in the order they sealed.
    #[test]
    fn sealed_a_chat_message_waits_behind_a_gesture_waiting_on_its_crop() {
        let (mut state, effects) = run([
            down(S),
            ready(1, 1),
            moved(1, 100, 100),
            moved(1, 400, 400),
            words(1, "first"),
            up(),
            last(1, Some("first")),
            chatted("second"),
        ]);
        assert!(
            prompts(&effects).is_empty(),
            "the message overtook the crop"
        );
        let late = step(&mut state, Input::Cropped(1, 0, None));
        let p = prompts(&late);
        assert_eq!(p.len(), 2);
        assert_eq!(first_screen(p[0]), "AQ==", "the gesture first");
        assert_eq!(p[1], &vec![ContentBlock::from("second")]);
    }

    /// A message from the chat touches no gesture in flight: the chord held
    /// is still held, and seals as it would have.
    #[test]
    fn sealed_a_chat_message_touches_no_gesture_in_flight() {
        let (mut state, _) = run([down(S), ready(1, 1), words(1, "held")]);
        let before = format!("{:?}", state.phase);
        let effects = step(&mut state, chatted("meanwhile"));
        assert_eq!(format!("{:?}", state.phase), before);
        assert_eq!(prompts(&effects), [&vec![ContentBlock::from("meanwhile")]]);
        let sealed = [up(), last(1, Some("held"))]
            .into_iter()
            .flat_map(|input| step(&mut state, input))
            .collect::<Vec<_>>();
        let ContentBlock::Text(words) = &prompts(&sealed)[0][0] else {
            panic!("words first")
        };
        assert_eq!(words.text, "held");
    }

    #[test]
    fn sealed_a_crop_that_could_not_be_made_still_hands_the_prompt_on() {
        let (mut state, _) = run([
            down(S),
            ready(1, 1),
            moved(1, 100, 100),
            moved(1, 400, 400),
            words(1, "x"),
            up(),
            last(1, Some("x")),
        ]);
        assert_eq!(
            prompts(&step(&mut state, Input::Cropped(1, 0, None))).len(),
            1
        );
    }

    // ── determinism ──────────────────────────────────────────────────────
    #[test]
    fn determinism_the_same_inputs_give_the_same_effects() {
        let timeline = || {
            let mut t = spoken(1, 1, "a");
            t.extend([
                down(W),
                ready(2, 2),
                moved(2, 10, 10),
                moved(2, 300, 300),
                up(),
                typed(2, "b"),
                sent(2, "b"),
            ]);
            t
        };
        assert_eq!(run(timeline()).1, run(timeline()).1);
    }

    // ── what the table says besides ─────────────────────────────────────
    #[test]
    fn armed_sounds_on_the_press_and_sealed_on_the_seal() {
        let (_, effects) = run(spoken(1, 1, "x"));
        let sounds: Vec<_> = effects
            .iter()
            .filter(|e| matches!(e, Effect::Play(_)))
            .collect();
        assert_eq!(
            sounds,
            [&Effect::Play(Moment::Armed), &Effect::Play(Moment::Sealed)]
        );
    }

    #[test]
    fn a_written_gesture_opens_its_field_only_when_let_go() {
        let (held, _) = run([down(W), ready(1, 1)]);
        assert!(matches!(
            held.phase,
            Phase::Written(Written::Ready {
                typing: Typing::Held,
                ..
            })
        ));
        let (let_go, effects) = run([down(W), ready(1, 1), up()]);
        assert!(matches!(
            let_go.phase,
            Phase::Written(Written::Ready {
                typing: Typing::Open(_),
                ..
            })
        ));
        assert_eq!(effects.last(), Some(&Effect::StopPointer));
    }

    #[test]
    fn words_replace_rather_than_append() {
        let (_, effects) = run([
            down(S),
            ready(1, 1),
            words(1, "what"),
            words(1, "what is this"),
            up(),
            last(1, Some("what is this")),
        ]);
        let p = prompts(&effects);
        let ContentBlock::Text(t) = &p[0][0] else {
            panic!("words first")
        };
        assert_eq!(t.text, "what is this");
    }

    #[test]
    fn open_settings_opens_the_settings_for_that_permission() {
        let (_, effects) = run([Input::Grant(Grant::OpenSettings(Permission::Chord))]);
        assert_eq!(effects, [Effect::OpenSettings(Permission::Chord)]);
    }
}
