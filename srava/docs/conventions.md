# srava — Conventions

The one way each recurring pattern is done across components, with its reason.
A reviewer checks every change against this list; a component's own patterns
are in its `conventions.md`, which links here and does not repeat it. The
contract these serve is [`design.md`](design.md). The conventions every part
of this repository shares are in the
[repository's conventions](../../docs/conventions.md).

## Structure

- **A component's pure core is separate from what touches the world**, so its
  rules are tested with no device present.
- **A contract is owned by the component depended on** and changed only there;
  a dependent never widens it.
- **Each component is one folder of `srava/` named for it: its crates, and
  its one `docs/` pair linking up to this one.** A change to one
  component, code and docs together, stays inside its folder, so
  components can change in parallel.
- **Code for one platform is `#[cfg(target_os = …)]`-gated**, and a suppression
  true on only some targets is `cfg_attr`-gated to them, so every host builds
  and lints clean.

## Names

- **A term the design defines keeps its name in code** — never renamed,
  shortened or wrapped. A renamed term needs a translation, and the
  translation is where drift starts.
- **A number that encodes a decision is a named constant** whose doc says why
  it is that number.

## Formatting

- **`rustfmt` with its defaults**; `.editorconfig` for the rest: UTF-8, LF, a
  final newline, spaces. Lines stop at 100 in Rust and 78 in Markdown.

## Lints

- **Every crate takes the workspace lints** (`[lints] workspace = true`):
  clippy `all` and `pedantic`, `missing_debug_implementations`,
  `unreachable_pub`, `unused_qualifications`, `rust_2018_idioms`. CI denies
  every warning.
- **`#![forbid(unsafe_code)]` in every crate** but the one that must call the
  windowing system, which denies it and allows it only where it says why.
- **A lint is suppressed with `#[expect(lint, reason = "…")]`, never
  `#[allow]`**, so a suppression cannot outlive its cause.
- **Outside tests, a value relied on is taken with `expect("<what holds>")`,
  never `unwrap()`**, so a panic names what broke.

## Code

- **A lock is taken as `.lock().unwrap_or_else(PoisonError::into_inner)`.** A
  panic ends the process, so poisoning is only met while unwinding.
- **A state machine keeps each state's data in that state**, so a state it
  cannot reach is one the code cannot build.
- **A match on a contract's closed type names every variant, with no
  wildcard.** A new variant then fails to compile in every component that
  must decide what it means, instead of falling to a default. Inside a
  component, a wildcard that means "every other case" on purpose is
  allowed.
- **JSON crossing a boundary is renamed once per type**, with
  `#[serde(rename_all = "camelCase")]`.
- **A value written in two languages is generated from one, or held equal by a
  test** — never by a comment.
- **A generated file is never edited by hand.** A test fails when it is stale
  and names the command that regenerates it.

## Comments

- **Every module opens with a `//!` doc** saying what it is and why it is
  there.
- **A comment says why, never what**: the constraint, the failure it
  prevents, the choice it rejects. What the code does is read from the code.
- **A comment cites a doc by path and section**, never by an id that can go
  stale.

## Contracts

- **A contract reports through a callback, never a blocking return**, so no
  input waits behind a person or a device.
- **Nothing reports while holding a lock the report could reach back
  through.**
- **A message to the agent names its session when it is ordered**, never by
  reading state later: state can move between decision and send.
- **An option or choice is matched by its kind or id, never its label.** A
  label is prose an agent wrote.

## Errors

- **Libraries use `thiserror`**, keeping the cause as `#[source]`, never
  flattened into a `String`.
- **`anyhow` only in Launcher**, whose failures are reported, never matched.
- **A pure core has no error type.** Failure there is a state or an input.

## Logging

- **`tracing`, structured.** Only Launcher installs a subscriber; pure cores
  log nothing.
- **A message is lowercase prose saying what happened or did not**, with data
  in fields: a failure is `error = %e`.

  | level | for |
  |---|---|
  | `error` | a capability lost for the rest of the run |
  | `warn` | one operation failed, and srava carried on without it |
  | `info` | a lifecycle step: started, ready, connected |
  | `debug` | the flow of one event |

- **A person's words, their screens, window titles, the agent's text, a
  device's name, a folder path and an agent command never reach a log.** A
  type holding any of them writes its own `Debug`, naming only its shape and
  size, and a test named for what it hides (`…_debugs_without_…`) pins it;
  a component cites that test and does not restate the rule.
- **An agent's error keeps its code and message, never its data**, logged or
  held. The data is the agent's, and may hold a person's words.

## Threads and processes

- **A thread is started with `thread::Builder`, named `srava-<role>`**, and a
  failure to start it is handled.
- **Every wait on a child process is bounded**; past the bound it is killed
  and reaped.
- **A panic ends the process**
  ([Launcher's guarantee](../launcher/docs/design.md) §2, guard `panic`).
- **An audio or UI callback never waits**; what it would wait for is dropped.

## Tests

- **A guard is tested under its own name** (`consent_…`), in the component
  that settles it, so a search for the name finds every test of it.
- **A thing that must not compile is checked with `trybuild`.**
- **Substitutes live in one place**, and report only what a test tells them.
- **A test against a substitute of the crate's own trait is an integration
  test** in `tests/`; a unit test would link a second copy of the trait.
- **A test waiting on another thread polls to a deadline**; only a check that
  something does *not* happen waits a fixed margin.
- **A fixture is the smallest value that makes the claim.**
- **A test that needs a screen, microphone, chord or agent is written, and
  what it checks also goes on its component's by-hand list.** It either
  skips visibly when the device is missing or is `#[ignore]`d and run with
  `--ignored` on a machine that has it; both show in the test output, so
  it is never silently absent.

## Dependencies and CI

- **A new dependency needs a reason** a reviewer accepts.
- **A dependency two crates use is declared once**, in
  `[workspace.dependencies]`, at the least version required (`"1"`, not
  `"1.0"`).
- **`cargo deny` gates advisories, licences, bans and sources.** An advisory
  is ignored only by id, with the reason and the crate that brings it in.

Before proposing a commit, run what CI runs, from `srava/`:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps`
- `cargo deny check`
- in `surface/app`: `npm run check`, `npm test`, `npm run build`

## Commits and docs

- **A commit subject is one imperative sentence** saying what the change does;
  no prefix, no trailer.
- **A change to the contract or a pattern updates its doc in the same
  commit.**
- **Docs state the current state only**; git holds the history.
