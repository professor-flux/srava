//! Emptiness, made unrepresentable.
//!
//! The gesture asks about words that are nothing and a drawing with nothing
//! in it. A condition the type already forbids is one the gesture does not
//! have to get right (`prompt-builder/docs/conventions.md`, Writing).

use core::fmt;

/// A list with at least one element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonEmpty<T> {
    head: T,
    tail: Vec<T>,
}

impl<T> NonEmpty<T> {
    pub fn new(head: T, tail: Vec<T>) -> Self {
        Self { head, tail }
    }

    /// `None` when `items` is empty.
    pub fn from_vec(items: Vec<T>) -> Option<Self> {
        let mut items = items.into_iter();
        let head = items.next()?;
        Some(Self {
            head,
            tail: items.collect(),
        })
    }

    pub const fn first(&self) -> &T {
        &self.head
    }

    pub const fn len(&self) -> usize {
        self.tail.len() + 1
    }

    /// Always false. Present so that the question has an honest answer rather
    /// than a silenced lint.
    pub const fn is_empty(&self) -> bool {
        false
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        core::iter::once(&self.head).chain(self.tail.iter())
    }

    /// Grows the list; it stays non-empty by construction either way.
    pub fn push(&mut self, item: T) {
        self.tail.push(item);
    }
}

impl<T> IntoIterator for NonEmpty<T> {
    type Item = T;
    type IntoIter = core::iter::Chain<core::iter::Once<T>, std::vec::IntoIter<T>>;

    fn into_iter(self) -> Self::IntoIter {
        core::iter::once(self.head).chain(self.tail)
    }
}

impl<'a, T> IntoIterator for &'a NonEmpty<T> {
    type Item = &'a T;
    type IntoIter = core::iter::Chain<core::iter::Once<&'a T>, core::slice::Iter<'a, T>>;

    fn into_iter(self) -> Self::IntoIter {
        core::iter::once(&self.head).chain(self.tail.iter())
    }
}

/// A text that carries something a person actually said or wrote.
///
/// Whitespace alone is rejected, because the contract says whitespace
/// alone is not text: a held chord and silence is the ordinary way to change
/// one's mind, and it is the ordinary thing a transcriber returns for it.
///
/// The value is judged trimmed and kept whole. What a person dictated is
/// theirs, and trimming it here would be this layer editing the question.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NonEmptyText(String);

impl NonEmptyText {
    /// `None` when `text` is empty or contains nothing but whitespace.
    pub fn new(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        if text.trim().is_empty() {
            return None;
        }
        Some(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Debug for NonEmptyText {
    /// The length, never the text.
    ///
    /// This type holds what a person said or typed, and `Debug` is how text
    /// reaches a log by accident: every type carrying an utterance —
    /// `Spoken`, `Written`, `Told`, `State` — derives `Debug` over it, so a
    /// single `?` on any of them would print the words. The guarantee that
    /// speech is not a diagnostic belongs to this type rather than to the
    /// vigilance of whoever writes the next `debug!`.
    ///
    /// `Display` still writes the text: showing a person their own words is
    /// a deliberate act, and the surfaces do it. Only the accidental route
    /// is closed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NonEmptyText(<{} chars>)", self.0.chars().count())
    }
}

impl fmt::Display for NonEmptyText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_has_no_non_empty_form() {
        assert!(NonEmpty::<u8>::from_vec(Vec::new()).is_none());
    }

    #[test]
    fn every_element_survives_the_round_trip() {
        let n = NonEmpty::from_vec(vec![1, 2, 3]).expect("three is more than none");
        assert_eq!(n.len(), 3);
        assert_eq!(n.first(), &1);
        assert_eq!(n.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!((&n).into_iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(n.into_iter().collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn pushing_grows_the_list_without_touching_its_head() {
        let mut n = NonEmpty::new(1, Vec::new());
        n.push(2);
        n.push(3);
        assert_eq!(n.first(), &1);
        assert_eq!(n.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn silence_is_not_text() {
        assert!(NonEmptyText::new("").is_none());
        assert!(NonEmptyText::new("   \n\t ").is_none());
        assert!(NonEmptyText::new("what is this").is_some());
    }

    #[test]
    fn what_a_person_said_is_kept_whole() {
        let text = NonEmptyText::new("  what is this  ").expect("not silence");
        assert_eq!(text.as_str(), "  what is this  ");
    }

    /// The guarantee every type carrying an utterance leans on: `Debug`
    /// cannot print a person's words, so no `debug!` above this can leak
    /// them by accident.
    #[test]
    fn debug_reports_the_length_and_never_the_words() {
        let text = NonEmptyText::new("my private question").expect("not silence");
        let printed = format!("{text:?}");
        assert!(
            !printed.contains("private"),
            "Debug leaked a person's words: {printed}"
        );
        assert_eq!(printed, "NonEmptyText(<19 chars>)");
    }

    /// Derived `Debug` on a type that holds one must stay redacted too —
    /// this is the route by which words would actually escape.
    #[test]
    fn a_type_holding_one_does_not_leak_it_either() {
        #[derive(Debug)]
        #[expect(dead_code, reason = "read only through Debug, which is the point")]
        struct Holder(Option<NonEmptyText>);

        let printed = format!("{:?}", Holder(NonEmptyText::new("my private question")));
        assert!(
            !printed.contains("private"),
            "a derived Debug leaked the words: {printed}"
        );
    }

    /// Display is the deliberate act, and must still show the words.
    #[test]
    fn display_still_writes_what_was_said() {
        let text = NonEmptyText::new("what is this").expect("not silence");
        assert_eq!(format!("{text}"), "what is this");
    }
}
