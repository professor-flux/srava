//! Telling a page what to draw: by evaluating its own `receive` in its own
//! webview, typed per surface, with the latest of each kind kept for
//! the page's handshake.
//!
//! Evaluated rather than emitted: an event is delivered to whichever
//! listener names it, and a page allowed to listen can name any window. A
//! script evaluated here reaches this page and nothing else, and needs no
//! grant.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use tracing::warn;

use crate::window::surface::Surface;

/// Everything one surface can be told. One enum per surface, so a window can
/// only be sent its own kinds: that is the type, not a routing table.
pub(crate) trait Told: Serialize + Clone + Send + Sync + 'static {
    /// Which kind this is, as the page spells it; also what a log line
    /// carries instead of the value.
    fn kind(&self) -> &'static str;
    /// The kind this one takes back, so a page loading afterwards is not
    /// handed a capture the overlay has withdrawn, or a field that closed.
    fn undoes(&self) -> Option<&'static str> {
        None
    }
}

/// A surface's page, reached only through its `Told`.
pub(crate) struct Page<T> {
    surface: Arc<Surface>,
    /// The latest thing sent of each kind, in the order sent, kept so it
    /// can be sent again once the page says it has loaded.
    ///
    /// A script evaluated before the page's bridge exists reaches nothing —
    /// and the surface cannot replay what it never received. Without this the
    /// first `show` of a run is silently dropped, and the surface paints its
    /// empty state exactly as it would for a render that did nothing.
    sent: Arc<Mutex<Vec<T>>>,
}

impl<T> Clone for Page<T> {
    fn clone(&self) -> Self {
        Self {
            surface: Arc::clone(&self.surface),
            sent: Arc::clone(&self.sent),
        }
    }
}

// Not derived: what is kept carries agent text, a person's words and
// captures, and a log line gets their count, never them.
impl<T> fmt::Debug for Page<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kept = self
            .sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        f.debug_struct("Page")
            .field("kept", &kept)
            .finish_non_exhaustive()
    }
}

impl<T: Told> Page<T> {
    pub(crate) fn new(surface: Arc<Surface>) -> Self {
        Self {
            surface,
            sent: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Tells the page something to draw, and keeps it to tell again.
    pub(crate) fn send(&self, told: T) {
        // Kept before it is delivered, so a handshake taken in between sends
        // it again rather than missing it.
        let delivered = told.clone();
        {
            // The latest of each kind, in the order they were sent: a window
            // hears several kinds, and the one that lost the race with its
            // page's load is not always the last.
            let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
            keep(&mut sent, told);
        }
        deliver(&self.surface, &delivered);
    }

    /// Sends the latest of each kind again, for a page that has just loaded.
    pub(crate) fn resend(&self) {
        let sent = self
            .sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for told in &sent {
            deliver(&self.surface, told);
        }
    }
}

/// Keeps `told` as the latest of its kind, in the order sent, and drops
/// whatever it undoes.
fn keep<T: Told>(sent: &mut Vec<T>, told: T) {
    let undone = told.undoes();
    sent.retain(|kept| kept.kind() != told.kind() && Some(kept.kind()) != undone);
    sent.push(told);
}

/// The script that hands `told` to the page's own `receive`, or `None` if it
/// cannot be serialised.
fn script(told: &impl Told) -> Option<String> {
    let json = serde_json::to_string(told).ok()?;
    Some(format!("window.__srava && window.__srava.receive({json});"))
}

fn deliver<T: Told>(surface: &Surface, told: &T) {
    if let Some(script) = script(told) {
        surface.evaluate(&script, told.kind());
    } else {
        warn!(
            kind = told.kind(),
            "a surface was told something unserialisable"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{keep, script};
    use crate::surfaces::overlay::contract::OverlayTold;

    fn kinds(sent: &[OverlayTold]) -> Vec<&'static str> {
        use super::Told as _;
        sent.iter().map(OverlayTold::kind).collect()
    }

    /// A sheet taken down is not put back up by a page that loaded again: a
    /// gesture that has ended has no trail left to draw.
    #[test]
    fn a_withdrawal_takes_back_the_watching() {
        let mut sent = Vec::new();
        keep(&mut sent, OverlayTold::Watch);
        keep(&mut sent, OverlayTold::Withdraw);
        assert_eq!(kinds(&sent), ["withdraw"]);

        keep(&mut sent, OverlayTold::Watch);
        assert_eq!(sent.len(), 2, "watching does not undo a withdrawal");
    }

    /// A closed field is not opened again by a page that loaded again: the
    /// close takes back the opening, and the next opening stands.
    #[test]
    fn a_closed_field_takes_back_its_opening() {
        use super::Told as _;
        use crate::surfaces::answer::contract::AnswerTold;

        let mut sent = Vec::new();
        keep(&mut sent, AnswerTold::OpenField(String::new()));
        keep(&mut sent, AnswerTold::CloseField);
        assert_eq!(
            sent.iter().map(AnswerTold::kind).collect::<Vec<_>>(),
            ["closeField"]
        );

        keep(&mut sent, AnswerTold::OpenField(String::new()));
        assert_eq!(sent.len(), 2, "an opening does not undo a close");
    }

    /// What reaches the page is one call to its own `receive`, guarded, with
    /// the value as JSON — never a name the page could route elsewhere.
    #[test]
    fn the_host_delivers_by_calling_the_pages_own_receive() {
        assert_eq!(
            script(&OverlayTold::Withdraw).as_deref(),
            Some(r#"window.__srava && window.__srava.receive({"kind":"withdraw"});"#)
        );
        assert_eq!(
            script(&OverlayTold::Watch).as_deref(),
            Some(r#"window.__srava && window.__srava.receive({"kind":"watch"});"#)
        );
    }
}
