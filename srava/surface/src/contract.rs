//! The whole host↔page contract in one builder: every command, every
//! type a page is told, and the TypeScript generated from them. Nothing here
//! is an event — a page is told what to draw by evaluation (`bridge::page`).

use specta_typescript::Typescript;
use tauri_specta::{Builder, collect_commands};

use crate::surfaces::{answer, consent, listening, overlay, sessions, settings};

pub(crate) fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            listening::contract::listening,
            consent::contract::consent,
            answer::contract::answer,
            overlay::contract::overlay,
            sessions::contract::sessions,
            settings::contract::settings,
        ])
        // Not reachable from any command's signature, so named here: the
        // page's `receive` is typed from these.
        .typ::<listening::contract::ListeningTold>()
        .typ::<consent::contract::ConsentTold>()
        .typ::<answer::contract::AnswerTold>()
        .typ::<overlay::contract::OverlayTold>()
        .typ::<sessions::contract::SessionsTold>()
        .typ::<settings::contract::SettingsTold>()
        // `u64` and `i64` cross as a JS number. Post counts and prompt
        // numbers stay far below 2^53; a JSON-RPC request id is the agent's
        // to choose, and past 2^53 it loses precision on the page
        // (`surface/docs/design.md` §4, Open assumptions).
        .dangerously_cast_bigints_to_number()
}

/// Writes `bindings.ts` to `path`.
///
/// # Errors
///
/// If specta cannot express a type, or the file cannot be written.
pub fn export_bindings(path: &std::path::Path) -> Result<(), String> {
    builder()
        .export(Typescript::default(), path)
        .map_err(|e| e.to_string())
}
