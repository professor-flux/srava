//! The values a page reads that Rust also sizes or places a window by,
//! written once — here, as the constants — and generated into the page's
//! `shared.css`. A value only Rust reads has no CSS copy at all; a
//! value only the page reads is hand-written in `tokens.css`.

use crate::screens::listening;

use crate::surfaces::{answer, consent, sessions};

/// The Tailwind class a shared length is also named as, where a page sizes
/// something by it — `w-answer` reads `--answer-width` — so the page writes
/// a name, never a hand-written value, and the guards allow it as window
/// geometry.
#[derive(Clone, Copy)]
enum Named {
    /// `w-<name>`: Tailwind's `--width-*`.
    Width(&'static str),
    /// `max-h-<name>`: Tailwind's `--max-height-*`.
    MaxHeight(&'static str),
    /// `size-<name>`: Tailwind's `--size-*`.
    Size(&'static str),
    /// `p-<name>`, `gap-<name>`, `left-<name>`, `w-<name>`, `h-<name>`…:
    /// Tailwind's `--spacing-*`.
    Spacing(&'static str),
    /// `leading-<name>`: Tailwind's `--leading-*`.
    Leading(&'static str),
}

/// Every shared value, as the custom property the page reads, the constant
/// it is, and the Tailwind names a page sizes by — none for a length read
/// only through its custom property (`#root`'s padding, a script). The one
/// place a token's name meets its number.
const TOKENS: [(&str, f64, &[Named]); 18] = [
    (
        "hud-pad-x",
        listening::HUD_PAD_X,
        &[Named::Spacing("hud-x")],
    ),
    (
        "hud-pad-y",
        listening::HUD_PAD_Y,
        &[Named::Spacing("hud-y")],
    ),
    (
        "hud-line",
        listening::HUD_LINE,
        &[Named::Spacing("hud-line"), Named::Leading("hud-line")],
    ),
    (
        "wave-bar",
        listening::WAVE_BAR,
        &[Named::Spacing("wave-bar")],
    ),
    (
        "wave-gap",
        listening::WAVE_GAP,
        &[Named::Spacing("wave-gap")],
    ),
    (
        "wave-rail",
        listening::WAVE_RAIL,
        &[Named::Spacing("wave-rail")],
    ),
    (
        "consent-width",
        consent::CONSENT_WIDTH,
        &[Named::Width("consent")],
    ),
    (
        "answer-width",
        answer::ANSWER_WIDTH,
        &[Named::Width("answer")],
    ),
    (
        "answer-max-h",
        answer::ANSWER_MAX_HEIGHT,
        &[Named::MaxHeight("answer")],
    ),
    ("sessions-panel-width", sessions::PANEL_WIDTH, &[]),
    ("sessions-width", sessions::SESSIONS_WIDTH, &[]),
    ("sessions-max-h", sessions::SESSIONS_MAX_HEIGHT, &[]),
    (
        "conversation-width",
        sessions::CONVERSATION_WIDTH,
        &[Named::Width("conversation")],
    ),
    (
        "sessions-open-width",
        sessions::OPEN_WIDTH,
        &[Named::Width("sessions-open")],
    ),
    ("conversation-max-h", sessions::CONVERSATION_MAX_HEIGHT, &[]),
    (
        "peek-handle",
        crate::window::place::PEEK,
        &[Named::Size("peek-handle")],
    ),
    ("shadow-side", crate::window::size::SHADOW_SIDE, &[]),
    ("shadow-below", crate::window::size::SHADOW_BELOW, &[]),
];

/// The custom properties `export_tokens` declares, without their `--`.
pub fn shared_token_names() -> impl Iterator<Item = &'static str> {
    TOKENS.iter().map(|&(name, _, _)| name)
}

/// The whole text of `app/src/design/shared.css`. Every value is a length
/// in CSS pixels, written as Rust's `Display` writes the number: `22px`,
/// never `22.0px`.
pub fn export_tokens() -> String {
    use std::fmt::Write as _;

    let mut css = String::from(
        "/* Generated from the Rust constants by `srava_surface::export_tokens`.\n \
         * Do not edit: UPDATE_TOKENS=1 cargo test -p srava-surface --test tokens */\n\n:root {\n",
    );
    for (name, px, _) in TOKENS {
        writeln!(css, "  --{name}: {px}px;").expect("a String never fails to write");
    }
    css.push_str(
        "}\n\n/* The shared lengths a page sizes by, as Tailwind names (`w-answer`). */\n\
         @theme inline {\n",
    );
    for (name, _, named) in TOKENS {
        for n in named {
            let theme = match n {
                Named::Width(class) => format!("--width-{class}"),
                Named::MaxHeight(class) => format!("--max-height-{class}"),
                Named::Size(class) => format!("--size-{class}"),
                Named::Spacing(class) => format!("--spacing-{class}"),
                Named::Leading(class) => format!("--leading-{class}"),
            };
            writeln!(css, "  {theme}: var(--{name});").expect("a String never fails to write");
        }
    }
    css.push_str("}\n");
    css
}

#[cfg(test)]
mod tests {
    use super::{TOKENS, export_tokens};

    /// A whole number is written without a fraction, as the file wrote it by
    /// hand, and each token is one declaration in one `:root` block.
    #[test]
    fn a_length_is_written_as_the_page_writes_it() {
        let css = export_tokens();
        assert!(css.contains("  --hud-pad-x: 22px;\n"), "{css}");
        assert!(css.contains("  --answer-width: 316px;\n"), "{css}");
        assert_eq!(css.matches(":root {").count(), 1);
        assert_eq!(css.matches("px;").count(), TOKENS.len());
    }

    /// A length a page sizes something by is a Tailwind name too, reading
    /// the custom property — never the number a second time.
    #[test]
    fn a_length_a_page_sizes_by_is_a_tailwind_name() {
        let css = export_tokens();
        assert!(css.contains("@theme inline {\n"), "{css}");
        assert!(
            css.contains("  --width-answer: var(--answer-width);\n"),
            "{css}"
        );
        assert!(
            css.contains("  --max-height-answer: var(--answer-max-h);\n"),
            "{css}"
        );
        assert!(
            css.contains("  --width-conversation: var(--conversation-width);\n"),
            "{css}"
        );
        assert!(
            css.contains("  --width-sessions-open: var(--sessions-open-width);\n"),
            "{css}"
        );
        assert!(
            css.contains("  --size-peek-handle: var(--peek-handle);\n"),
            "{css}"
        );
        assert!(
            !css.contains("--width-hud"),
            "a length no page sizes by has no name: {css}"
        );
    }
}
