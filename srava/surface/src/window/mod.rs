//! Windows: a pre-warmed surface, whether it is on screen, how it moves, and
//! where it goes. Nothing here knows which surface a window is for.

pub(crate) mod motion;
// Moved verbatim from lib.rs's module list.
#[cfg_attr(
    not(any(target_os = "macos", test)),
    expect(
        dead_code,
        reason = "the y-up rules are applied by appkit, which only macOS compiles"
    )
)]
pub(crate) mod place;
pub(crate) mod presence;
pub(crate) mod size;
pub(crate) mod spec;
pub(crate) mod surface;
