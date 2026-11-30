//! Linux has no pane to send a person to for either permission this
//! crate's `Capture` or `Chord` can lack (`Permission`,
//! prompt-builder/docs/design.md §1) — `open` logs and returns.

use srava_prompt_builder::{Grants, Permission};
use tracing::debug;

#[derive(Debug, Default, Clone, Copy)]
pub struct HyprlandGrants;

impl Grants for HyprlandGrants {
    fn open(&self, permission: Permission) {
        debug!(?permission, "no settings pane exists for this platform");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_permission_neither_panics_nor_blocks() {
        let grants = HyprlandGrants;
        grants.open(Permission::Capture);
        grants.open(Permission::Chord);
    }
}
