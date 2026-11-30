//! Tauri's own build step: reads `tauri.conf.json` and the capability files
//! beside it. Built without the CLI, the pages come from `devUrl` and nothing
//! is embedded; `tauri build` embeds `frontendDist`.

fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        // Declared, so each becomes a permission a capability must grant:
        // a window may call only the command its capability names.
        tauri_build::AppManifest::new().commands(&[
            "listening",
            "consent",
            "answer",
            "overlay",
            "sessions",
            "settings",
        ]),
    ))
    .expect("the Tauri build step");
}
