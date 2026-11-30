//! What the listening panel is told and what it may say, typed on both
//! sides; `app/src/bindings.ts` is generated from these.

use crate::screens::listening::{Frame, WAVE_COUNT};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::bridge::newest::Said;
use crate::bridge::page::Told;

/// What the listening panel is told to draw. No `Debug`: `line` is a
/// person's speech as soon as there is any.
#[derive(Clone, Serialize, Type)]
pub(crate) struct ListeningFrame {
    line: String,
    bars: [f64; WAVE_COUNT],
    open: bool,
}

impl ListeningFrame {
    pub(crate) fn of(frame: &Frame) -> Self {
        Self {
            line: frame.line.clone(),
            bars: frame.bars,
            open: frame.open,
        }
    }
}

/// Everything the listening panel can be told.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum ListeningTold {
    Frame(ListeningFrame),
}

impl Told for ListeningTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Frame(_) => "frame",
        }
    }
}

/// Everything the listening panel may say.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum ListeningSaid {
    /// The page's `receive` exists; what was sent before it reached nothing.
    Ready,
    /// The natural width of the one line the panel draws, in CSS pixels
    /// (`surfaces::listening::extent`).
    Span {
        #[specta(type = specta_typescript::Number)]
        line: f64,
    },
}

impl Said for ListeningSaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Span { .. } => "span",
        }
    }
    fn latest_wins(&self) -> bool {
        matches!(self, Self::Span { .. })
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for ListeningSaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        match self {
            Self::Ready | Self::Span { .. } => None,
        }
    }
}
/// What the listening command reaches.
pub(crate) struct Wired {
    pub(crate) present: std::sync::Arc<super::ListeningPresent>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Everything the listening panel says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn listening(
    webview: tauri::Webview,
    seq: u64,
    said: ListeningSaid,
    wired: tauri::State<'_, Wired>,
) {
    if !super::SPEC.speaks(webview.label()) {
        tracing::warn!(
            from = webview.label(),
            kind = said.kind(),
            "a window posted something that is not its to say"
        );
        return;
    }
    if !crate::table::belongs(&said, crate::table::Window::Listening) {
        tracing::warn!(
            kind = said.kind(),
            "a page sent a message for a screen its window does not show"
        );
        return;
    }
    let fresh = wired
        .newest
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .fresh(super::SPEC.label, seq, &said);
    if !fresh {
        tracing::debug!(
            seq,
            kind = said.kind(),
            "a post overtaken by a later one of its kind was dropped"
        );
        return;
    }
    match said {
        // Anything sent while the page was loading reached nothing, so it is
        // sent again — to it, and to no other window.
        ListeningSaid::Ready => wired.present.resend(),
        ListeningSaid::Span { line } => wired.present.span(line),
    }
}

#[cfg(test)]
mod tests {
    /// Every message this window's page can send reaches only a screen this
    /// window shows (`surface/docs/design.md` §2, Each screen shown once).
    #[test]
    fn mounted_a_windows_messages_reach_only_its_screens() {
        use crate::table::{Mounted as _, Window, window};
        let all = [
            (ListeningSaid::Ready, None),
            (ListeningSaid::Span { line: 1.0 }, None),
        ];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Listening, "{}", said.kind());
            }
        }
    }

    use super::*;

    /// The one width the listening page posts, in its own spelling.
    #[test]
    fn a_span_arrives_as_the_width_of_one_line() {
        let message: ListeningSaid = serde_json::from_str(r#"{"kind":"span","line":402.25}"#)
            .expect("the shape the page posts");
        let ListeningSaid::Span { line } = message else {
            panic!("a measurement of the line is a span");
        };
        assert_eq!(line.to_bits(), 402.25f64.to_bits());
    }

    /// The frame, in the spelling the listening page reads.
    #[test]
    fn the_listening_panel_is_told_its_line_and_its_bars() {
        let mut panel = crate::screens::listening::listened::Listened::default();
        let (_, frame) = panel.show(&srava_prompt_builder::Listening::Open {
            words: Some(srava_prompt_builder::Text::new("what is this")),
            level: srava_prompt_builder::Loudness::new(0.0),
            near: srava_prompt_builder::Point::new(0, 0),
        });
        let frame = frame.expect("up");

        let json = serde_json::to_value(ListeningFrame::of(&frame)).expect("serialisable");
        assert_eq!(
            json["line"], "what is this",
            "the words replace the offer to listen the moment there are any"
        );
        assert_eq!(json["bars"].as_array().map(Vec::len), Some(WAVE_COUNT));
        assert_eq!(json["open"], true);

        let told = serde_json::to_value(ListeningTold::Frame(ListeningFrame::of(&frame)))
            .expect("serialisable");
        assert_eq!(told["kind"], "frame", "the envelope's tag");
        assert_eq!(
            told["value"]["line"], "what is this",
            "the frame is its value"
        );
    }
}
