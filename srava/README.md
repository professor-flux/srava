# srava

A client for the Agent Client Protocol. What distinguishes it from other ACP
clients is where a turn begins.

srava takes its input from a gesture: a chord pressed, a question spoken
while it is held or typed once it is let go, and the screen exactly as it
was at the moment the chord went down.

The rest is what any competent ACP client does — open a session, carry a
prompt, render what comes back, and put the agent's own requests in front of a
person who can answer them. srava is not a different kind of agent. It is a
different way in.

## The contract

[`docs/design.md`](docs/design.md) and [`docs/conventions.md`](docs/conventions.md)
are the system contract, and each component has its own pair in
`<component>/docs/`. Code that disagrees with them is wrong.
[`AGENTS.md`](AGENTS.md) says how they are kept.

## Shape

Ports and adapters around a pure core: the core takes inputs and returns
effects, and something outside it does the work and reports back. Every
operation has a substitute, so the whole gesture runs in tests with no screen,
microphone, chord or agent present.

```
docs/             the system contract
agent-link/       the protocol client
session-manager/  the open sessions, and which is current
turn-view/        each turn, and the agent's questions
prompt-builder/
  prompts         the gesture, the drawing, the prompt
  utterance       the spoken source · the traits it is heard through
  speech          microphone · transcription (cpal, whisper.cpp)
  macos           chord · capture · sound · grants
settings/         what a person chooses · the file · the store
surface/          the windows, the screens, the pages and the tray
launcher/
  connect         addressing · the one listener Agent Link takes · the parts a setting swaps live
  srava           the binary — wiring, applying settings, and the Tauri app's configuration
  fakes           test substitutes, dev only
```

Each component folder holds its own `docs/` pair beside its code.

## Platforms

There are no downloadable app builds yet. On macOS the Swift helper is
referenced inside the build directory, so run srava on the machine where
you built it and retain that directory. Copying the binary to another Mac
is not supported. Packaged distribution is deferred.

srava runs on macOS, and on Linux under Hyprland (checked on 0.56.2) configured
in hyprlang, not Lua. Windows is planned, not supported: srava builds there
and its tests pass, checked in CI on demand, so the shared code stays
portable until it is.

On Linux srava also needs, at run time, `hyprctl`, `grim`, `pw-play`, the
freedesktop sound theme, and a portal with `GlobalShortcuts`
(`xdg-desktop-portal-hyprland`). The portal knows srava only by a desktop
entry named for its app id, which nothing installs yet; make
`~/.local/share/applications/dev.srava.shell.desktop` once:

```
[Desktop Entry]
Type=Application
Name=srava
Exec=/path/to/srava
NoDisplay=true
```

## Building

The toolchain is pinned in the repository root's `rust-toolchain.toml`;
`rustup` will fetch it. Every command below runs from `srava/`.
Beyond Rust:

- **`cmake`** and a **C++ compiler** — `whisper-rs` builds whisper.cpp from
  source. `brew install cmake` on macOS.
- **`libclang`** — `bindgen` generates the whisper.cpp bindings. It comes with
  the Xcode command line tools on macOS, and with `libclang-dev` elsewhere.
- **macOS 14+** and **Xcode command line tools** with the **macOS 14 SDK** —
  `prompt-builder/macos` compiles a small Swift helper for the chord and
  the capture.
- **On Linux**, the webview stack and the microphone need their headers:
  `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libasound2-dev`.

Only `prompt-builder/speech` and the binary need `cmake` and `libclang`. Everything
built against the fakes — `cargo test -p srava-prompt-builder` included — never
compiles whisper.cpp.

```
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo deny check              # cargo install cargo-deny
```

The pages are a React app in `surface/app`, built by the project-local
Tauri CLI. Rust builds and tests without Node; the pages need it:

```
cd surface/app && npm ci && cd -           # once
surface/app/node_modules/.bin/tauri dev    # run, pages live-reloading
surface/app/node_modules/.bin/tauri build  # a release build
cd surface/app && npm test                 # pages, in WebKit
```

In `surface/app`, `npm run check` runs ESLint and `tsc`, and
`npm run storybook` shows the surfaces in their states. Where WebKit cannot
start locally, `SRAVA_BROWSER=chromium npm test` runs the pages' tests in
Chromium; CI runs them in WebKit.

`surface/app/src/design/shared.css` and `surface/app/src/bindings.ts`
are generated from the Rust and committed. After changing a shared constant or
a surface's contract, regenerate them with
`UPDATE_TOKENS=1 cargo test -p srava-surface --test tokens` and
`UPDATE_BINDINGS=1 cargo test -p srava-surface --test bindings`.
`surface/app/src/design/design-system.css` is generated from the design
system, `design-system.json`, and committed; after re-exporting the JSON,
regenerate it with
`UPDATE_DESIGN_SYSTEM=1 cargo test -p srava-surface --test design_system`.

Release builds go through the CLI (`tauri build`). A plain `cargo build`
embeds no pages: it loads them from the dev server under the looser `devCsp`,
so it is for development only, and a `--release` build made that way refuses
to start.

## Running

Hold the speak chord and speak; let go to ask. Or press the type chord, let
go, type, and press **Enter** to ask — Escape gives up. The defaults are
**fn** to speak and **fn+shift** to type on macOS, and **ctrl+alt** and
**ctrl+shift** on Linux. The sessions panel is in the menu bar.

Change the chords, the agent, the folder sessions open in, the microphone,
the sounds and launch at login from the tray's **Settings…**; they are kept
in `<config dir>/srava/settings.toml`.

- `SRAVA_AGENT` overrides the saved agent for one run: `claude` (the
  default), `codex`, or a command line of its own.
- `SRAVA_CWD` overrides the saved folder for one run. With no folder chosen,
  a session opens in the directory srava was started in, or your home
  directory when that is `/` — as it is for an app opened from the Finder.

On first run srava downloads the transcription model (141 MiB) into the
platform cache directory. It loads on a background thread, so the windows
appear immediately; a chord pressed before it finishes reports that it could
not hear rather than waiting.
