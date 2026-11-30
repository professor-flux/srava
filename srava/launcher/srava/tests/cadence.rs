//! A value written in two components, held equal where both are seen
//! (`docs/conventions.md`, Code): Surface's waveform ticks at its
//! `--wave-tick` token, and Prompt Builder reports the room every
//! `LOUDNESS_EVERY_MS`. Neither may read the other, so the binary, which
//! depends on both, checks them.

use std::path::Path;

fn token(name: &str) -> String {
    let css = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../surface/app/src/design/tokens.css"),
    )
    .expect("Surface's tokens.css");
    let needle = format!("--{name}:");
    let start = css
        .find(&needle)
        .unwrap_or_else(|| panic!("`--{name}` is not in tokens.css"))
        + needle.len();
    let rest = &css[start..];
    let end = rest.find(';').expect("a terminated declaration");
    rest[..end].trim().to_owned()
}

/// One bar per report of the room: the waveform's tick is the source's
/// reporting interval, and a stylesheet that animated at another rate would
/// be smoothing over a number it does not set.
#[test]
fn the_waveform_ticks_as_often_as_the_room_is_reported() {
    assert_eq!(
        token("wave-tick"),
        format!("{}ms", srava_utterance::spoken::LOUDNESS_EVERY_MS),
        "`--wave-tick` and `LOUDNESS_EVERY_MS` disagree"
    );
}
