//! whisper.cpp, behind `srava_utterance::spoken::model::Transcriber`.

use std::path::Path;
use std::sync::{Mutex, Once};

use srava_utterance::spoken::model::{TranscribeError, Transcriber};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

use crate::fetch;

/// whisper.cpp, loaded once and used for every gesture.
pub struct Whisper {
    context: WhisperContext,
    /// Created lazily on first use and then kept. Creating a state allocates
    /// roughly 200 MB of compute buffers, and the cadence calls `transcribe`
    /// twice a second while a chord is held — building one per call would
    /// churn gigabytes over a single utterance. `Mutex` rather than a plain
    /// field because `full` needs `&mut WhisperState` while `Transcriber`
    /// gives only `&self`; serialising is correct, since one person speaks
    /// one utterance at a time and the cadence is the only caller.
    state: Mutex<Option<WhisperState>>,
}

impl core::fmt::Debug for Whisper {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Whisper").finish_non_exhaustive()
    }
}

impl Whisper {
    /// Load the model, fetching it first if it is not already present.
    ///
    /// # Errors
    ///
    /// [`TranscribeError::NoModel`] when it is absent and cannot be fetched,
    /// [`TranscribeError::Corrupt`] when the file is not a model.
    pub fn load() -> Result<Self, TranscribeError> {
        let path = fetch::ensure_model().map_err(|e| {
            tracing::warn!(error = %e, "the model could not be obtained");
            TranscribeError::NoModel
        })?;
        Self::load_from(&path)
    }

    /// Load from a known path. Separated so the failure arms are testable
    /// without a 141 MiB file.
    ///
    /// # Errors
    ///
    /// As [`Self::load`].
    pub(crate) fn load_from(path: &Path) -> Result<Self, TranscribeError> {
        // whisper.cpp and ggml log internally — model-load lines, and with
        // real speech, the decoded text of every token — through a channel
        // `set_print_*` does not touch: it goes straight to stderr unless
        // these hooks are installed. Installed, it goes to whisper-rs's
        // trampoline, which this crate builds with no logging backend
        // (`Cargo.toml`), so the trampoline drops it. The words never reach
        // stderr or the `log` facade.
        //
        // Guarded by a `Once` so the intent — install before any model
        // loads — reads plainly at the one call site that matters.
        static INSTALL_LOGGING_HOOKS: Once = Once::new();
        INSTALL_LOGGING_HOOKS.call_once(whisper_rs::install_logging_hooks);

        if !path.exists() {
            return Err(TranscribeError::NoModel);
        }
        let path = path
            .to_str()
            .ok_or_else(|| TranscribeError::Failed("the model path is not UTF-8".into()))?;
        let context = WhisperContext::new_with_params(path, WhisperContextParameters::default())
            .map_err(|e| {
                tracing::warn!(error = %e, "the model would not load");
                TranscribeError::Corrupt
            })?;
        Ok(Self {
            context,
            state: Mutex::new(None),
        })
    }
}

impl Transcriber for Whisper {
    fn transcribe(&self, samples: &[f32]) -> Result<String, TranscribeError> {
        if samples.is_empty() {
            return Ok(String::new());
        }

        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.is_none() {
            let created = self
                .context
                .create_state()
                .map_err(|e| TranscribeError::Failed(e.into()))?;
            *guard = Some(created);
        }
        let state = guard
            .as_mut()
            .expect("just populated above if it was empty");

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        // Nothing is printed: a transcript on stdout is a person's words in a
        // log, and the segments are read back below in any case.
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);

        state
            .full(params, samples)
            .map_err(|e| TranscribeError::Failed(e.into()))?;

        // `full_n_segments` returns a plain count, and each segment is
        // fetched by index; `to_str_lossy` rather than `to_str` because a
        // model may emit a partial UTF-8 sequence at a segment boundary, and
        // losing a character is better than losing the utterance.
        let mut text = String::new();
        for i in 0..state.full_n_segments() {
            let Some(segment) = state.get_segment(i) else {
                continue;
            };
            let piece = segment
                .to_str_lossy()
                .map_err(|e| TranscribeError::Failed(e.into()))?;
            text.push_str(&piece);
        }
        Ok(spoken(&text))
    }
}

/// What was said, with the model's own annotations taken out.
///
/// Whisper narrates what it hears as well as transcribing it: silence comes
/// back as `[BLANK_AUDIO]`, and music, applause or an inaudible passage as
/// their own bracketed notes. None of it was spoken, so none of it is a
/// person's words — and all of it was reaching the panel and the agent as if
/// it were. A held chord in a quiet room said `[BLANK_AUDIO]`.
///
/// Anything in a closed pair of round or square brackets goes, wherever it
/// sits in the line, and the spacing left behind is closed up. Dropping
/// bracketed text cannot lose speech: a person speaking produces no
/// brackets, because the transcriber has no key to type one with — every
/// bracket in a transcript is the model's own aside. A bracket never closed
/// is kept, with everything after it: it is not known to be an aside, and
/// the rest of the line may be words.
///
/// Pure, and tested without a model, which is the only way any of this is
/// tested at all (`docs/conventions.md`).
pub fn spoken(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        match c {
            '[' | '(' => {
                let Some(end) = closing(rest) else {
                    // Never closed, so not known to be an aside: everything
                    // from here is kept, since dropping it could drop words.
                    out.push_str(rest);
                    break;
                };
                rest = &rest[end..];
            }
            // A close with nothing open is the model's, and no word.
            ']' | ')' => rest = &rest[1..],
            _ => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    // One space between words, and none at either end: removing an aside
    // from the middle of a line leaves two spaces where it stood.
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the bracketed group `text` opens with ends, just past its close, or
/// `None` when it never closes. Groups nest, of either kind.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defect this exists for: a chord held in a quiet room reached the
    /// panel, and the agent, saying `[BLANK_AUDIO]`.
    #[test]
    fn the_models_own_asides_are_not_a_persons_words() {
        assert_eq!(spoken("[BLANK_AUDIO]"), "");
        assert_eq!(spoken(" [ BLANK_AUDIO ] "), "");
        assert_eq!(spoken("(upbeat music)"), "");
        assert_eq!(spoken("[ Silence ]"), "");
    }

    /// Wherever it sits, and the spacing it leaves behind is closed up: an
    /// aside in the middle of a sentence would otherwise leave two spaces.
    #[test]
    fn an_aside_goes_from_anywhere_in_the_line() {
        assert_eq!(
            spoken("delete the staging database [BLANK_AUDIO] now"),
            "delete the staging database now"
        );
        assert_eq!(spoken("[BLANK_AUDIO] what is this"), "what is this");
        assert_eq!(spoken("what is this [BLANK_AUDIO]"), "what is this");
    }

    /// What was actually said crosses untouched, including its punctuation:
    /// this trims and collapses whitespace and removes nothing else.
    #[test]
    fn what_was_said_is_left_alone() {
        assert_eq!(
            spoken(" Why does the panel flicker? "),
            "Why does the panel flicker?"
        );
        assert_eq!(spoken(""), "");
    }

    /// A bracket the model never closed does not swallow the rest of the
    /// utterance; one it never opened must not be an underflow.
    #[test]
    fn an_unbalanced_bracket_is_survivable() {
        assert_eq!(spoken("what is this ]"), "what is this");
        assert_eq!(spoken("[unclosed what is this"), "[unclosed what is this");
        assert_eq!(
            spoken("[BLANK_AUDIO] what (is this"),
            "what (is this",
            "a closed aside still goes before an open one"
        );
    }

    /// The model is 141 MiB and a test that needs one is not a test in this
    /// repository (`docs/conventions.md`). What is checked here is that its
    /// absence is reported as absence rather than as a panic — the arm every
    /// machine without the model takes.
    #[test]
    fn a_missing_model_is_reported_rather_than_panicking() {
        let missing = Path::new("/nonexistent/ggml-base.en.bin");
        assert!(matches!(
            Whisper::load_from(missing),
            Err(TranscribeError::NoModel)
        ));
    }

    /// A file that exists but is not a model. The specific failure a
    /// truncated download produces if it ever reaches the loader.
    #[test]
    fn a_file_that_is_not_a_model_is_corrupt_rather_than_missing() {
        let path = std::env::temp_dir().join("srava-not-a-model.bin");
        std::fs::write(&path, b"this is not a whisper model").expect("a temp file");
        let result = Whisper::load_from(&path);
        let _ = std::fs::remove_file(&path);
        assert!(
            matches!(result, Err(TranscribeError::Corrupt)),
            "expected Corrupt, got {result:?}"
        );
    }
}
