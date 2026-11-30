//! A chord is written in two components, held equal where both are seen
//! (`docs/conventions.md`, Code): Settings builds a `Chord` only from its
//! platform table, and the platform part binds only what it accepts. Neither
//! may read the other, so the binary, which depends on both, checks them.

#[cfg(target_os = "linux")]
mod hyprland {
    use srava_settings::{Chord, Modifier, Platform};

    const ALL: [Modifier; 5] = [
        Modifier::Ctrl,
        Modifier::Alt,
        Modifier::Shift,
        Modifier::Super,
        Modifier::Fn,
    ];

    /// Every set of the five modifiers, whatever its size: a chord Settings
    /// offers on Hyprland is one the Hyprland part binds, and the reverse.
    #[test]
    fn hyprland_binds_exactly_the_chords_settings_offers_there() {
        for bits in 0_u8..32 {
            let set: Vec<Modifier> = ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, m)| m)
                .collect();
            let written: Vec<&str> = set.iter().map(|m| m.as_str()).collect();
            let written = written.join("+");
            let offered = Chord::new(Platform::Hyprland, set).is_ok();
            assert_eq!(
                offered,
                srava_hyprland::chord::can_bind(&written),
                "Settings and Hyprland disagree about {written:?}"
            );
        }
    }
}
