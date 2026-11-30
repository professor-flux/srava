//! Pure: a sealed gesture or a message from the chat → ACP's
//! `ContentBlock`s. A gesture's are in one order: the words, every screen
//! (the pointer's first), each mark's region cut out, then the context; a
//! message's are its words alone (`prompt-builder/docs/conventions.md`,
//! Writing). Nothing else is added: only what the person gave
//! (`prompt-builder/docs/design.md` §2).
//!
//! Each region cut out says which mark it is in its `_meta`, where ACP lets
//! a type carry custom information, under srava's own key
//! (<https://agentclientprotocol.com/protocol/extensibility>); an agent may
//! make no assumption about it. `mark_of` reads it back, beside `marked`,
//! the one place it is written, so a screen showing the prompt again can
//! tell a mark from a screen.

use std::fmt;

use agent_client_protocol_schema::v1::{ImageContent, Meta, TextContent};

use crate::contract::{
    CapturePixels, ContentBlock, Image, Rect, Referent, SessionId, Snapshot, To,
};
use crate::drawing::{self, Mark};
use crate::nonempty::NonEmptyText;

/// The key under `_meta` that is srava's, and under it the mark's number.
const SRAVA: &str = "srava";
const MARK: &str = "mark";

/// What a prompt is made from. Only `gesture` makes one, so every prompt
/// passed the gesture's rules.
#[derive(Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "held only until handed on, one per prompt, and moved, never copied"
)]
pub(crate) enum Sealed {
    /// A gesture that sealed: its snapshot, its words and what was drawn.
    Gesture {
        snapshot: Snapshot,
        words: NonEmptyText,
        marks: Vec<Mark>,
    },
    /// A message written in a conversation: the session it was written in,
    /// and its words, and nothing else. No screen was captured for it and
    /// nothing was pointed at.
    Chat {
        session: SessionId,
        words: NonEmptyText,
    },
}

impl Sealed {
    /// Called by `gesture` when a gesture seals, and nowhere else.
    pub(crate) const fn gesture(snapshot: Snapshot, words: NonEmptyText, marks: Vec<Mark>) -> Self {
        Self::Gesture {
            snapshot,
            words,
            marks,
        }
    }

    /// Called by `gesture` for a message from the chat, and nowhere else.
    pub(crate) const fn chat(session: SessionId, words: NonEmptyText) -> Self {
        Self::Chat { session, words }
    }

    /// The session its prompt is for: a message goes to the conversation it
    /// was written in; a gesture names none.
    pub(crate) fn to(&self) -> To {
        match self {
            Self::Gesture { .. } => To::Current,
            Self::Chat { session, .. } => To::Session(session.clone()),
        }
    }
}

/// The shape, never the words or the screens.
impl fmt::Debug for Sealed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gesture {
                snapshot, marks, ..
            } => f
                .debug_struct("Gesture")
                .field("screens", &snapshot.screens().len())
                .field("marks", &marks.len())
                .finish_non_exhaustive(),
            Self::Chat { session, .. } => f
                .debug_struct("Chat")
                .field("session", session)
                .finish_non_exhaustive(),
        }
    }
}

/// The one way a prompt is made: from a `Sealed`, which only `gesture` makes
/// (`prompt-builder/docs/conventions.md`, Writing). Pure and total, so the
/// same `Sealed` builds the same prompt. `cropped` is each mark's region cut
/// out, in the order drawn; a message from the chat has none.
pub(crate) fn prompt(sealed: &Sealed, cropped: &[Option<Image>]) -> Vec<ContentBlock> {
    let (snapshot, words, marks) = match sealed {
        Sealed::Chat { words, .. } => {
            return vec![ContentBlock::Text(TextContent::new(words.as_str()))];
        }
        Sealed::Gesture {
            snapshot,
            words,
            marks,
        } => (snapshot, words, marks),
    };
    let mut blocks = vec![ContentBlock::Text(TextContent::new(words.as_str()))];
    blocks.extend(snapshot.screens().iter().map(|screen| image(&screen.image)));
    for (mark, crop) in cropped.iter().enumerate() {
        if let Some(crop) = crop {
            blocks.push(marked(crop, mark + 1));
        }
    }
    blocks.push(ContentBlock::Text(TextContent::new(context(
        snapshot, words, marks, cropped,
    ))));
    blocks
}

/// Which mark an image is the region of, from its `_meta` as `prompt`
/// writes it (from 1, in the order drawn); `None` for any other image — a
/// screen, or one srava did not cut out.
#[must_use]
pub fn mark_of(meta: Option<&Meta>) -> Option<u64> {
    meta?.get(SRAVA)?.get(MARK)?.as_u64()
}

/// The region mark `mark` (from 1) was drawn over, cut out, saying so:
/// `_meta: { "srava": { "mark": mark } }`. The one writer of the key:
/// `prompt` builds each region with it, and a screen's test builds a mark
/// as a prompt would.
#[must_use]
pub fn marked(crop: &Image, mark: usize) -> ContentBlock {
    let mut meta = Meta::new();
    meta.insert(SRAVA.to_owned(), serde_json::json!({ MARK: mark }));
    ContentBlock::Image(ImageContent::new(base64(&crop.bytes), crop.mime.as_str()).meta(meta))
}

fn image(image: &Image) -> ContentBlock {
    ContentBlock::Image(ImageContent::new(base64(&image.bytes), image.mime.as_str()))
}

/// Where the person pointed, what was under it, what they drew over, and the
/// window in front. A drawing is the person's own answer to "what was this",
/// so what the system found under the pointer is not sent beside it.
fn context(
    snapshot: &Snapshot,
    words: &NonEmptyText,
    marks: &[Mark],
    cropped: &[Option<Image>],
) -> String {
    let first = &snapshot.pointer_screen().image;
    let mut lines = vec![format!(
        "Pointer at ({}, {}) in the first screen, a {}x{} capture.",
        snapshot.pointer().x(),
        snapshot.pointer().y(),
        first.size.width(),
        first.size.height()
    )];
    if marks.is_empty() {
        match snapshot.under() {
            Some(Referent::Element(element)) => lines.push(match &element.name {
                Some(name) => format!(
                    "Over: {} \"{}\" at {}.",
                    element.role,
                    name,
                    place(element.frame)
                ),
                None => format!("Over: {} at {}.", element.role, place(element.frame)),
            }),
            Some(Referent::Region(region)) => {
                lines.push(format!("Around: {}.", place(*region)));
            }
            None => {}
        }
    } else if let [mark] = marks {
        lines.push(format!(
            "Drawn over: {}, by hand.",
            place(drawing::region(&mark.strokes, first.size))
        ));
        if cropped.first().is_some_and(Option::is_some) {
            lines.push("The image after the screens is that region, cut out.".to_owned());
        }
    } else {
        let full_words = words.as_str();
        for (i, mark) in marks.iter().enumerate() {
            let region = drawing::region(&mark.strokes, first.size);
            let speech = incremental_speech(
                &mark.speech_at_start,
                marks
                    .get(i + 1)
                    .map_or(full_words, |next| &next.speech_at_start),
            );
            let mut line = format!("Mark {} drawn over: {}, by hand.", i + 1, place(region));
            if !speech.is_empty() {
                use std::fmt::Write;
                let _ = write!(line, " While saying: \"{speech}\".");
            }
            if cropped.get(i).is_some_and(Option::is_some) {
                use std::fmt::Write;
                let _ = write!(
                    line,
                    " Image {} after the screens is that region, cut out.",
                    i + 1
                );
            }
            lines.push(line);
        }
    }
    if let Some(window) = snapshot.window() {
        lines.push(format!(
            "Frontmost window: \"{}\" ({}).",
            window.title, window.app_id
        ));
    }
    lines.join("\n")
}

/// The speech during one mark: what was added between this mark's start
/// speech and the next mark's start speech (or the final words). Compared
/// word by word, never mid-word, so a whisper correction to an earlier word
/// cannot turn a later word into a fragment: `to` is sent whole when the
/// words up to it were not a clean prefix of `to`, rather than a partial
/// word built from a matching character count.
fn incremental_speech(from: &str, to: &str) -> String {
    if let Some(added) = to.strip_prefix(from) {
        return added.trim().to_owned();
    }
    let from_words: Vec<&str> = from.split_whitespace().collect();
    let to_words: Vec<&str> = to.split_whitespace().collect();
    let shared = from_words
        .iter()
        .zip(&to_words)
        .take_while(|(a, b)| a == b)
        .count();
    if shared == from_words.len() {
        return to_words[shared..].join(" ");
    }
    to.trim().to_owned()
}

/// `(x, y), w×h` in the picture's pixels.
fn place(rect: Rect<CapturePixels>) -> String {
    format!(
        "({}, {}), {}x{}",
        rect.origin().x(),
        rect.origin().y(),
        rect.size().width(),
        rect.size().height()
    )
}

/// Standard base64 with padding, which is what an image content block
/// carries.
///
/// Written here rather than depended on: Prompt Builder imports ACP's schema
/// and nothing else, and an encoder is twenty lines of pure arithmetic.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                let index = (triple >> (18 - 6 * i)) & 0x3f;
                out.push(char::from(ALPHABET[index as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{NonEmpty, Point, Size, Stroke};
    use crate::fixtures::{image, snapshot, snapshot_over_element};

    fn words(s: &str) -> NonEmptyText {
        NonEmptyText::new(s).expect("not blank")
    }

    fn kinds(blocks: &[ContentBlock]) -> Vec<&'static str> {
        blocks
            .iter()
            .map(|b| match b {
                ContentBlock::Text(_) => "text",
                ContentBlock::Image(_) => "image",
                _ => "other",
            })
            .collect()
    }

    fn context(blocks: &[ContentBlock]) -> &str {
        let Some(ContentBlock::Text(t)) = blocks.last() else {
            panic!("the context is the last block");
        };
        &t.text
    }

    fn one_mark() -> Vec<Mark> {
        vec![Mark {
            strokes: NonEmpty::new(
                Stroke::new(NonEmpty::new(
                    Point::new(400, 200),
                    vec![Point::new(500, 300)],
                )),
                Vec::new(),
            ),
            speech_at_start: String::new(),
        }]
    }

    fn two_marks() -> Vec<Mark> {
        vec![
            Mark {
                strokes: NonEmpty::new(
                    Stroke::new(NonEmpty::new(
                        Point::new(100, 100),
                        vec![Point::new(200, 200)],
                    )),
                    Vec::new(),
                ),
                speech_at_start: "this button".to_owned(),
            },
            Mark {
                strokes: NonEmpty::new(
                    Stroke::new(NonEmpty::new(
                        Point::new(600, 600),
                        vec![Point::new(700, 700)],
                    )),
                    Vec::new(),
                ),
                speech_at_start: "this button and this dropdown".to_owned(),
            },
        ]
    }

    #[test]
    fn nothing_added_a_prompt_is_the_words_every_screen_the_cut_out_then_the_context() {
        let sealed = Sealed::gesture(snapshot(1), words("what is this"), one_mark());
        let cut = image(9, 50, 50);
        let blocks = prompt(&sealed, &[Some((*cut).clone())]);
        assert_eq!(kinds(&blocks), ["text", "image", "image", "image", "text"]);
        let ContentBlock::Text(first) = &blocks[0] else {
            panic!("words first")
        };
        assert_eq!(first.text, "what is this");
    }

    #[test]
    fn nothing_added_a_message_from_the_chat_is_its_words_alone() {
        let blocks = prompt(&Sealed::chat(SessionId::new("s1"), words("and then?")), &[]);
        assert_eq!(kinds(&blocks), ["text"]);
        let ContentBlock::Text(only) = &blocks[0] else {
            panic!("words alone")
        };
        assert_eq!(only.text, "and then?");
    }

    /// A message is for the conversation it was written in; a gesture names
    /// no session, and goes wherever prompts go.
    #[test]
    fn addressing_a_message_is_for_its_own_session_and_a_gesture_for_the_current_one() {
        let chat = Sealed::chat(SessionId::new("s1"), words("and then?"));
        assert_eq!(chat.to(), To::Session(SessionId::new("s1")));
        let gesture = Sealed::gesture(snapshot(1), words("x"), Vec::new());
        assert_eq!(gesture.to(), To::Current);
    }

    /// Each image's mark as `mark_of` reads it, in the order sent.
    fn marks_read(blocks: &[ContentBlock]) -> Vec<Option<u64>> {
        blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Image(i) => Some(mark_of(i.meta.as_ref())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn marked_each_region_cut_out_says_which_mark_it_is_and_no_screen_does() {
        let sealed = Sealed::gesture(snapshot(1), words("these"), two_marks());
        let cut_a = image(9, 50, 50);
        let cut_b = image(10, 60, 60);
        let blocks = prompt(&sealed, &[Some((*cut_a).clone()), Some((*cut_b).clone())]);
        assert_eq!(
            marks_read(&blocks),
            [None, None, Some(1), Some(2)],
            "two screens, then each mark's region by its number"
        );
    }

    #[test]
    fn marked_a_region_not_cut_out_leaves_the_others_their_own_number() {
        let sealed = Sealed::gesture(snapshot(1), words("these"), two_marks());
        let cut_b = image(10, 60, 60);
        let blocks = prompt(&sealed, &[None, Some((*cut_b).clone())]);
        assert_eq!(marks_read(&blocks), [None, None, Some(2)]);
    }

    #[test]
    fn marked_an_image_that_is_not_sravas_is_no_mark() {
        let mut other = Meta::new();
        other.insert("zed.dev/mark".to_owned(), serde_json::json!(1));
        assert_eq!(mark_of(Some(&other)), None);
        assert_eq!(mark_of(None), None);
    }

    #[test]
    fn moment_a_prompt_carries_every_screen_of_its_snapshot_the_pointers_first() {
        let blocks = prompt(&Sealed::gesture(snapshot(1), words("x"), Vec::new()), &[]);
        let images: Vec<&str> = blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Image(i) => Some(i.data.as_str()),
                _ => None,
            })
            .collect();
        // base64 of [1] and of [101]
        assert_eq!(images, ["AQ==", "ZQ=="]);
    }

    #[test]
    fn nothing_added_the_context_is_only_where_the_person_pointed() {
        let blocks = prompt(
            &Sealed::gesture(snapshot_over_element(1), words("x"), Vec::new()),
            &[],
        );
        assert_eq!(
            context(&blocks),
            "Pointer at (10, 10) in the first screen, a 960x540 capture.\n\
             Over: button \"Send\" at (0, 0), 10x10.\n\
             Frontmost window: \"Notes\" (app)."
        );
    }

    #[test]
    fn nothing_added_a_drawing_is_named_and_outranks_what_was_under_the_pointer() {
        let marks = one_mark();
        let sealed = Sealed::gesture(snapshot_over_element(1), words("x"), marks.clone());
        let cut = image(9, 50, 50);
        let region = drawing::region(&marks[0].strokes, Size::new(960, 540));
        assert_eq!(
            context(&prompt(&sealed, &[Some((*cut).clone())])),
            format!(
                "Pointer at (10, 10) in the first screen, a 960x540 capture.\n\
                 Drawn over: ({}, {}), {}x{}, by hand.\n\
                 The image after the screens is that region, cut out.\n\
                 Frontmost window: \"Notes\" (app).",
                region.origin().x(),
                region.origin().y(),
                region.size().width(),
                region.size().height()
            )
        );
    }

    #[test]
    fn a_region_that_could_not_be_cut_out_still_sends_the_prompt() {
        let sealed = Sealed::gesture(snapshot(1), words("x"), one_mark());
        let blocks = prompt(&sealed, &[None]);
        assert_eq!(kinds(&blocks), ["text", "image", "image", "text"]);
        assert!(!context(&blocks).contains("cut out"));
    }

    #[test]
    fn determinism_the_same_sealed_gesture_builds_the_same_prompt() {
        let sealed = Sealed::gesture(snapshot_over_element(1), words("x"), one_mark());
        let cut = image(9, 50, 50);
        let cropped = [Some((*cut).clone())];
        assert_eq!(prompt(&sealed, &cropped), prompt(&sealed, &cropped));
    }

    #[test]
    fn a_sealed_gesture_or_message_debugs_without_its_words() {
        for sealed in [
            Sealed::gesture(snapshot(1), words("a secret"), Vec::new()),
            Sealed::chat(SessionId::new("s1"), words("a secret")),
        ] {
            let printed = format!("{sealed:?}");
            assert!(!printed.contains("secret"), "{printed}");
        }
    }

    #[test]
    fn base64_matches_the_standard_vectors() {
        for (input, expected) in [
            (&b""[..], ""),
            (&b"f"[..], "Zg=="),
            (&b"fo"[..], "Zm8="),
            (&b"foo"[..], "Zm9v"),
            (&b"foob"[..], "Zm9vYg=="),
            (&b"fooba"[..], "Zm9vYmE="),
            (&b"foobar"[..], "Zm9vYmFy"),
            (&[0xff, 0xff, 0xff][..], "////"),
        ] {
            assert_eq!(base64(input), expected, "{input:?}");
        }
    }

    // ── marks ────────────────────────────────────────────────────────────

    #[test]
    fn multi_mark_prompt_has_one_crop_image_per_mark() {
        let sealed = Sealed::gesture(snapshot(1), words("look at these"), two_marks());
        let cut_a = image(9, 50, 50);
        let cut_b = image(10, 60, 60);
        let blocks = prompt(&sealed, &[Some((*cut_a).clone()), Some((*cut_b).clone())]);
        // words, 2 screens, 2 crops, context
        assert_eq!(
            kinds(&blocks),
            ["text", "image", "image", "image", "image", "text"]
        );
    }

    #[test]
    fn multi_mark_context_names_each_mark_with_speech() {
        let sealed = Sealed::gesture(
            snapshot(1),
            words("this button and this dropdown"),
            two_marks(),
        );
        let cut_a = image(9, 50, 50);
        let cut_b = image(10, 60, 60);
        let blocks = prompt(&sealed, &[Some((*cut_a).clone()), Some((*cut_b).clone())]);
        let ctx = context(&blocks);
        assert!(ctx.contains("Mark 1"), "{ctx}");
        assert!(ctx.contains("Mark 2"), "{ctx}");
        assert!(ctx.contains("While saying: \"and this dropdown\""), "{ctx}");
        assert!(ctx.contains("Image 1 after the screens"), "{ctx}");
        assert!(ctx.contains("Image 2 after the screens"), "{ctx}");
    }

    #[test]
    fn incremental_speech_strips_a_cumulative_prefix() {
        assert_eq!(
            incremental_speech("this button", "this button and this dropdown"),
            "and this dropdown"
        );
    }

    #[test]
    fn incremental_speech_strips_a_cumulative_word_prefix() {
        assert_eq!(
            incremental_speech("this button", "this button and this dropdown"),
            "and this dropdown"
        );
    }

    #[test]
    fn nothing_added_a_corrected_word_is_never_split_mid_word() {
        assert_eq!(
            incremental_speech("this botton", "this button and this dropdown"),
            "this button and this dropdown",
        );
    }

    #[test]
    fn incremental_speech_from_empty() {
        assert_eq!(incremental_speech("", "this button"), "this button");
    }
}
