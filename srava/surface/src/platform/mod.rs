//! What a platform's own toolkit is asked for directly.

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(target_os = "linux")]
pub(crate) mod hyprland;
