//! What a window may do is its capability file, and Tauri refuses anything
//! it does not grant. These hold the files — and the pages — to the two
//! rules: each window calls only its own command, and nothing listens.
//!
//! Here, in the binary, because the capabilities, `build.rs` and the app's
//! configuration are the binary's (`launcher/docs/design.md` §3, The Tauri
//! app); the windows they name are Surface's window table. The binary's
//! share of Surface's `mounted` guarantee.

use std::path::{Path, PathBuf};

use srava_surface::table::Window;

/// Every window, from the window table.
const WINDOWS: [&str; 6] = [
    Window::Sessions.label(),
    Window::Answer.label(),
    Window::Consent.label(),
    Window::Listening.label(),
    Window::Overlay.label(),
    Window::Settings.label(),
];

fn capabilities() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities")
}

fn granted(window: &str) -> Vec<String> {
    let text = std::fs::read_to_string(capabilities().join(format!("{window}.json")))
        .unwrap_or_else(|e| panic!("{window}.json: {e}"));
    let json: serde_json::Value = serde_json::from_str(&text).expect("a capability is JSON");
    assert_eq!(
        json["windows"],
        serde_json::json!([window]),
        "{window}: one window"
    );
    json["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .map(|p| p.as_str().expect("a named permission").to_owned())
        .collect()
}

#[test]
fn mounted_each_window_may_call_only_its_own_command() {
    for window in WINDOWS {
        assert_eq!(granted(window), [format!("allow-{window}")], "{window}");
    }
    let files = std::fs::read_dir(capabilities())
        .expect("capabilities")
        .count();
    assert_eq!(
        files,
        WINDOWS.len(),
        "no capability file beyond one per window"
    );
}

/// Nothing listens: the host delivers by evaluating `receive`, so a page
/// that asked for another window's events would hold no grant to do it —
/// and no page's code asks. Each window hears only its own kinds because
/// each is told through its own `Told` type.
#[test]
fn mounted_the_bridge_listens_for_nothing_and_routes_only_its_own_kinds() {
    for window in WINDOWS {
        assert!(
            granted(window).iter().all(|p| !p.starts_with("core:event")),
            "{window} holds an event grant"
        );
    }
    let bindings = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../surface/app/src/bindings.ts"),
    )
    .expect("the generated bindings");
    assert!(
        !bindings.contains("@tauri-apps/api/event"),
        "the bindings listen"
    );
    for told in [
        "ListeningTold",
        "ConsentTold",
        "AnswerTold",
        "OverlayTold",
        "SessionsTold",
        "SettingsTold",
    ] {
        assert!(bindings.contains(told), "{told} is not in the bindings");
    }
}

/// The commands are named in three places, and they must be one list: a
/// command the builder registers but the app manifest leaves out is a
/// command Tauri grants no permission for — so no capability can hold any
/// window to it. The builder's list is read from the bindings it generates,
/// which `bindings.rs` holds to it.
#[test]
fn mounted_the_builder_the_manifest_and_the_capabilities_name_the_same_commands() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let quoted_after = |text: &str, marker: &str| -> Vec<String> {
        text.split(marker)
            .skip(1)
            .map(|rest| rest.split('"').nth(1).expect("a quoted name").to_owned())
            .collect()
    };

    let bindings =
        std::fs::read_to_string(root.join("../../surface/app/src/bindings.ts")).expect("bindings");
    let mut registered = quoted_after(&bindings, "__TAURI_INVOKE<");

    let build = std::fs::read_to_string(root.join("build.rs")).expect("build.rs");
    let list = build
        .split(".commands(&[")
        .nth(1)
        .and_then(|rest| rest.split("])").next())
        .expect("the app manifest's command list");
    let mut declared: Vec<String> = list
        .split(',')
        .map(|name| name.trim().trim_matches('"').to_owned())
        .filter(|name| !name.is_empty())
        .collect();

    let mut windows: Vec<String> = WINDOWS.iter().map(|w| (*w).to_owned()).collect();
    for list in [&mut registered, &mut declared, &mut windows] {
        list.sort();
    }
    assert_eq!(registered, windows, "the builder's commands");
    assert_eq!(declared, windows, "the app manifest's commands");
}
