//! Where macOS grants what srava lacks: the pane of System Settings for
//! each permission, opened without waiting.

use srava_prompt_builder::{Grants, Permission};

/// The pane that grants `permission`, as an `open` target.
pub(crate) const fn pane(permission: Permission) -> &'static str {
    match permission {
        Permission::Capture => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        }
        Permission::Chord => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        }
    }
}

/// System Settings, opened at the pane that grants a permission.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacosGrants;

impl Grants for MacosGrants {
    fn open(&self, permission: Permission) {
        open(pane(permission));
    }
}

/// On a thread of its own, and waited on there: `open` returns once System
/// Settings has the request, and nothing else waits behind a person's
/// settings.
#[cfg(target_os = "macos")]
fn open(url: &'static str) {
    use std::process::{Command, Stdio};
    use tracing::warn;

    if let Err(e) = std::thread::Builder::new()
        .name("srava-open-settings".into())
        .spawn(move || {
            let child = Command::new("open")
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn();
            let child = match child {
                Ok(child) => child,
                Err(e) => {
                    warn!(error = %e, "could not open System Settings");
                    return;
                }
            };
            match srava_process::wait_bounded(child, srava_process::TIMEOUT) {
                Ok(o) if !o.status.success() => {
                    let status = o.status;
                    warn!(?status, "System Settings would not open");
                }
                Ok(_) => {}
                Err(e) => warn!(error = %e, "could not open System Settings"),
            }
        })
    {
        warn!(error = %e, "could not open System Settings");
    }
}

#[cfg(not(target_os = "macos"))]
const fn open(_: &'static str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_permission_opens_its_own_pane() {
        assert!(pane(Permission::Capture).ends_with("Privacy_ScreenCapture"));
        assert!(pane(Permission::Chord).ends_with("Privacy_ListenEvent"));
    }
}
