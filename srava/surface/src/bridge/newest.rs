//! Dropping a post a later post of its kind overtook.
//!
//! A page numbers its posts in the order it made them. Posts are taken one
//! at a time on the main thread, but nothing in the transport promises they
//! arrive in the order they were made — so a measurement overtaken by a
//! later one is dropped here, rather than sizing a card after the size that
//! replaced it.

use std::collections::HashMap;
use std::hash::Hash;

/// What a surface can say, as far as numbering cares.
pub(crate) trait Said {
    /// Which message this is, for a log line that must not carry its body —
    /// `Typed` holds a person's words.
    fn kind(&self) -> &'static str;
    /// Whether only the latest of this kind counts. A measurement, a pair of
    /// widths, a field's whole contents and when a card was drawn each
    /// replace the one before; everything else is a thing a person did, or
    /// the handshake, and counts however it arrives.
    fn latest_wins(&self) -> bool;
    /// Whether this is the handshake, which starts the page's count again.
    fn is_ready(&self) -> bool;
}

/// The newest post taken from each window for each kind where only the
/// latest counts.
#[derive(Debug)]
pub(crate) struct Newest<W>(HashMap<(W, &'static str), u64>);

impl<W> Default for Newest<W> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<W: Copy + Eq + Hash> Newest<W> {
    /// Whether `said`, the `seq`th post `from` made, is to be taken.
    ///
    /// The handshake starts a page's count again: a page that loaded again
    /// numbers from one.
    pub(crate) fn fresh(&mut self, from: W, seq: u64, said: &impl Said) -> bool {
        if said.is_ready() {
            self.0.retain(|(window, _), _| *window != from);
            return true;
        }
        if !said.latest_wins() {
            return true;
        }
        let newest = self.0.entry((from, said.kind())).or_insert(0);
        if seq <= *newest {
            return false;
        }
        *newest = seq;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Newest;
    use crate::surfaces::answer::contract::AnswerSaid;
    use crate::surfaces::consent::contract::ConsentSaid;

    /// The consent card's measurement; its window is `'c'`.
    fn measured(height: f64) -> ConsentSaid {
        ConsentSaid::Measured {
            width: 420.0,
            height,
        }
    }

    /// The answer card's measurement; its window is `'a'`.
    fn answer_measured(height: f64) -> AnswerSaid {
        AnswerSaid::Measured {
            width: 420.0,
            height,
        }
    }

    fn typed(text: &str) -> AnswerSaid {
        AnswerSaid::Typed {
            text: text.to_owned(),
        }
    }

    /// A measurement or a field's contents overtaken by a later post of its
    /// kind is dropped: applied after it, it would undo the newer one.
    #[test]
    fn a_post_overtaken_by_a_later_one_of_its_kind_is_dropped() {
        let mut newest = Newest::default();
        assert!(newest.fresh('c', 2, &measured(200.0)));
        assert!(!newest.fresh('c', 1, &measured(100.0)), "an older size won");
        assert!(
            !newest.fresh('c', 2, &measured(100.0)),
            "a post taken twice"
        );
        assert!(newest.fresh('c', 3, &measured(300.0)));

        assert!(newest.fresh('a', 5, &typed("what is")));
        assert!(!newest.fresh('a', 4, &typed("what")), "older words won");
    }

    /// The listening panel's width and the consent card's drawing are
    /// latest-wins too: an older one applied last would size the panel for
    /// words it no longer shows, or arm a card from a drawing it replaced.
    #[test]
    fn a_span_and_a_drawing_overtaken_are_dropped() {
        use crate::surfaces::listening::contract::ListeningSaid;

        let span = |line| ListeningSaid::Span { line };
        let mut newest = Newest::default();
        assert!(newest.fresh('l', 2, &span(120.0)));
        assert!(!newest.fresh('l', 1, &span(100.0)), "an older width won");

        assert!(newest.fresh('c', 4, &ConsentSaid::Drawn { draw: 1 }));
        assert!(
            !newest.fresh('c', 3, &ConsentSaid::Drawn { draw: 1 }),
            "an older drawing won"
        );
    }

    /// Order is kept per window and per kind: a newer post of another kind,
    /// or from another window, overtakes nothing.
    #[test]
    fn order_is_kept_per_window_and_per_kind() {
        let mut newest = Newest::default();
        assert!(newest.fresh('a', 9, &typed("what")));
        assert!(newest.fresh('a', 3, &answer_measured(100.0)));
        assert!(newest.fresh('c', 1, &measured(100.0)));
    }

    /// What a person did counts however it arrives: a click, a dismissal or a
    /// stroke is never overtaken.
    #[test]
    fn what_a_person_did_is_never_dropped_for_its_order() {
        let mut newest = Newest::default();
        assert!(newest.fresh('a', 9, &AnswerSaid::Dismissed));
        assert!(newest.fresh('a', 1, &AnswerSaid::Dismissed));
        assert!(newest.fresh('a', 1, &AnswerSaid::GaveUp));
    }

    /// A page loaded again numbers its posts from one, and its handshake
    /// says so.
    #[test]
    fn a_page_that_loaded_again_is_counted_from_its_handshake() {
        let mut newest = Newest::default();
        assert!(newest.fresh('c', 40, &measured(100.0)));
        assert!(newest.fresh('a', 40, &answer_measured(100.0)));
        assert!(newest.fresh('c', 1, &ConsentSaid::Ready));
        assert!(newest.fresh('c', 2, &measured(120.0)));
        assert!(
            !newest.fresh('a', 2, &answer_measured(120.0)),
            "another window's count was reset"
        );
    }
}
