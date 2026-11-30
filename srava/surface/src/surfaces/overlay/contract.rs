//! What the overlay is told and what it may say, typed on both sides;
//! `app/src/bindings.ts` is generated from these.

use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::bridge::newest::Said;
use crate::bridge::page::Told;
use crate::screens::overlay::Position;

/// Everything the overlay can be told.
///
/// Nothing here is a picture: the sheet is transparent and a person looks at
/// their own screen. What crosses is where the pointer has been, so the
/// page can draw a trail behind it.
#[derive(Clone, Serialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum OverlayTold {
    /// The sheet is up and the pointer is being watched.
    Watch,
    /// The pointer was watched here. Drawn, never reported back: the host
    /// already has this position, which is where it came from.
    Point(Position),
    /// The pen is lifted: the next point starts a new line of the trail,
    /// joined to nothing (a new stroke of the drawing).
    Lift,
    /// Take the sheet down.
    Withdraw,
}

/// Where the pointer went, never printed.
impl fmt::Debug for OverlayTold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Watch => f.write_str("Watch"),
            Self::Point(_) => f.write_str("Point(..)"),
            Self::Lift => f.write_str("Lift"),
            Self::Withdraw => f.write_str("Withdraw"),
        }
    }
}

impl Told for OverlayTold {
    fn kind(&self) -> &'static str {
        match self {
            Self::Watch => "watch",
            Self::Point(_) => "point",
            Self::Lift => "lift",
            Self::Withdraw => "withdraw",
        }
    }
    fn undoes(&self) -> Option<&'static str> {
        matches!(self, Self::Withdraw).then_some("watch")
    }
}

/// Everything the overlay may say.
///
/// Only that it is ready. The drawing is watched natively and never travels
/// up from the page: a sheet that takes no pointer event has none to report.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum OverlaySaid {
    Ready,
}

impl Said for OverlaySaid {
    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
        }
    }
    fn latest_wins(&self) -> bool {
        false
    }
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// Which screen's component each message reaches (`crate::table`).
impl crate::table::Mounted for OverlaySaid {
    fn screen(&self) -> Option<crate::table::Screen> {
        match self {
            Self::Ready => None,
        }
    }
}
/// What the overlay command reaches.
pub(crate) struct Wired {
    pub(crate) canvas: std::sync::Arc<super::OverlayCanvas>,
    pub(crate) newest: std::sync::Mutex<crate::bridge::newest::Newest<&'static str>>,
}

/// Everything the overlay says arrives here, and only from it.
#[tauri::command]
#[specta::specta]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Tauri command takes its arguments by value"
)]
pub(crate) fn overlay(
    webview: tauri::Webview,
    seq: u64,
    said: OverlaySaid,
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
    if !crate::table::belongs(&said, crate::table::Window::Overlay) {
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
        OverlaySaid::Ready => wired.canvas.resend(),
    }
}

#[cfg(test)]
mod tests {
    /// Every message this window's page can send reaches only a screen this
    /// window shows (`surface/docs/design.md` §2, Each screen shown once).
    #[test]
    fn mounted_a_windows_messages_reach_only_its_screens() {
        use crate::table::{Mounted as _, Window, window};
        let all = [(OverlaySaid::Ready, None)];
        for (said, reaches) in all {
            assert_eq!(said.screen(), reaches, "{}", said.kind());
            if let Some(screen) = reaches {
                assert_eq!(window(screen), Window::Overlay, "{}", said.kind());
            }
        }
    }

    use super::*;

    /// On the wire, the page has nothing to report a drawing with. A
    /// sheet that took a pointer event could post one, and this is what says
    /// it cannot.
    #[test]
    fn the_page_cannot_report_a_drawing() {
        for json in [
            r#"{"kind":"drew","points":[{"x":1,"y":2}]}"#,
            r#"{"kind":"point","value":{"x":1,"y":2}}"#,
        ] {
            assert!(
                serde_json::from_str::<OverlaySaid>(json).is_err(),
                "the page posted a drawing: {json}"
            );
        }
    }

    /// Where the pointer has been crosses downward, so the page can draw a
    /// trail behind it.
    #[test]
    fn a_watched_position_crosses_to_the_page() {
        let told = serde_json::to_value(OverlayTold::Point(Position { x: 10.5, y: 80.25 }))
            .expect("serialisable");
        assert_eq!(told["kind"], "point");
        assert_eq!(told["value"]["x"], 10.5);
        assert_eq!(told["value"]["y"], 80.25);
    }

    /// Taking the sheet down undoes putting it up, so a page that loads late
    /// is not told to draw a trail for a gesture that has ended.
    #[test]
    fn withdrawing_undoes_watching() {
        assert_eq!(OverlayTold::Withdraw.undoes(), Some("watch"));
        assert_eq!(OverlayTold::Watch.undoes(), None);
    }

    /// Where the pointer has been is never in `Debug`.
    #[test]
    fn private_an_overlay_told_point_is_never_printed() {
        let told = OverlayTold::Point(Position { x: 123.5, y: 123.5 });
        assert!(!format!("{told:?}").contains("123.5"));
    }
}
