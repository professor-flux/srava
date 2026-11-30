//! What a surface's window is, declared by the surface itself.

/// A window's label, its page, and its title.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    /// The webview's label: how a message is attributed to its window, and
    /// the only name a capability file grants by.
    pub(crate) label: &'static str,
    /// The page the window loads, relative to the app's root.
    pub(crate) page: &'static str,
    pub(crate) title: &'static str,
}

impl Spec {
    /// Whether a webview labelled `label` is this surface's window: the only
    /// way a message is attributed, since nothing a page sends names one.
    pub(crate) fn speaks(&self, label: &str) -> bool {
        self.label == label
    }
}

#[cfg(test)]
mod tests {
    use crate::surfaces::{answer, consent, listening, overlay, sessions, settings};

    /// Hyprland knows a window by its title, not its label, and matches a
    /// window rule on it as a regular expression (`platform::hyprland`):
    /// two windows of one title would be taken for each other, and a
    /// metacharacter would match windows the title does not name.
    #[test]
    fn addressing_every_window_has_its_own_title_hyprland_can_match_literally() {
        let titles = [
            overlay::SPEC.title,
            listening::SPEC.title,
            consent::SPEC.title,
            answer::SPEC.title,
            sessions::SPEC.title,
            settings::SPEC.title,
        ];
        for (i, title) in titles.iter().enumerate() {
            assert!(
                !titles[i + 1..].contains(title),
                "two windows are titled {title:?}"
            );
            assert!(
                !title.contains(|c| ".^$*+?()[]{}|\\".contains(c)),
                "{title:?} holds a regular expression metacharacter"
            );
        }
    }
}
