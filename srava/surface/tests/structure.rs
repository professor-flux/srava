//! Where Surface sits among the components (`docs/design.md` §4): it depends
//! on the components whose screens it draws and on nothing that depends on
//! it. A wrong edge builds and tests fine — even a dev-only one — so only a
//! check that reads the manifest refuses it.
//!
//! The manifest is read through `cargo metadata`, which resolves each
//! `workspace = true` entry through the root `Cargo.toml` and names every
//! kind (normal, dev, build) and every target table.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One dependency of `srava-surface`, as Cargo resolved it.
#[derive(Debug)]
struct Dependency {
    name: String,
    /// `normal`, `dev` or `build`.
    kind: String,
    /// Where it is, for a path dependency; `None` for one from a registry.
    path: Option<PathBuf>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the workspace root")
}

fn dependencies() -> Vec<Dependency> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("cargo metadata runs");
    assert!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("cargo metadata is JSON");
    let package = metadata["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|p| p["name"] == "srava-surface")
        .expect("srava-surface is a workspace member");
    package["dependencies"]
        .as_array()
        .expect("dependencies")
        .iter()
        .map(|d| Dependency {
            name: d["name"].as_str().expect("a name").to_owned(),
            kind: d["kind"].as_str().unwrap_or("normal").to_owned(),
            path: d["path"].as_str().map(|p| {
                Path::new(p)
                    .canonicalize()
                    .expect("a path dependency exists")
            }),
        })
        .collect()
}

/// Nothing under `launcher/` is reachable from Surface, in any kind or
/// target: Launcher depends on Surface, and an arrow back would make a
/// cycle the rest of the tree cannot see.
#[test]
fn structure_surface_depends_on_nothing_under_launcher() {
    let launcher = root().join("launcher");
    let up: Vec<String> = dependencies()
        .into_iter()
        .filter(|d| d.path.as_ref().is_some_and(|p| p.starts_with(&launcher)))
        .map(|d| format!("{} ({})", d.name, d.kind))
        .collect();
    assert!(up.is_empty(), "Surface depends on Launcher's {up:?}");
}

/// Surface uses the components whose screens it draws — their contracts,
/// never their insides — and ACP's schema, plus each platform's own native
/// binding. Any other crate of srava's it named would be an edge the
/// design does not draw: a component's internal crate (`srava-utterance`,
/// `srava-speech`, `srava-macos`), Launcher's, or Agent Link, which
/// Surface never talks to.
#[test]
fn structure_surface_depends_only_on_the_components_whose_screens_it_draws() {
    const COMPONENTS: [&str; 4] = [
        "srava-prompt-builder",
        "srava-session-manager",
        "srava-settings",
        "srava-turn-view",
    ];
    // Not a component: `platform::hyprland`'s (`surface/src/platform/
    // hyprland.rs`) reach into `hyprctl`, a subprocess, not a native
    // library — Linux has no FFI crate for it the way `objc2` is
    // macOS's. `objc2`'s own crates are outside this workspace, so they
    // never reach this filter at all; `srava-hyprland` is a path
    // dependency and does, so it is named here explicitly instead.
    const PLATFORM_BINDINGS: [&str; 1] = ["srava-hyprland"];
    let root = root();
    let other: Vec<String> = dependencies()
        .into_iter()
        .filter(|d| d.path.as_ref().is_some_and(|p| p.starts_with(&root)))
        .filter(|d| !COMPONENTS.contains(&d.name.as_str()))
        .filter(|d| !PLATFORM_BINDINGS.contains(&d.name.as_str()))
        .map(|d| format!("{} ({})", d.name, d.kind))
        .collect();
    assert!(other.is_empty(), "Surface depends on {other:?}");
}
