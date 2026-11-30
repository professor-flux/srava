//! The sound the answer card makes.
//!
//! Sounding is synchronous and returns nothing: it cannot fail back into
//! what asked.

/// Sound a moment: anything that can make a short sound without being waited
/// on.
///
/// Returns nothing, so a sound cannot re-enter what asked, and because no
/// rule is decided by whether anything was audible: a sound that could be
/// waited on would put an audio device inside a turn's critical path.
///
/// A platform with no sounds implements this as nothing at all and breaks no
/// rule.
pub trait SoundSurface: Send + Sync {
    fn sound(&self, moment: Moment);
}

/// The moments a person cannot see.
///
/// Closed, and small on purpose: these are edges decided elsewhere, not a
/// general way to make noise. What each sounds like is the platform's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// A turn finished and there is an answer to read. The one that may land
    /// minutes later, while its asker is looking at something else.
    Answered,
}
