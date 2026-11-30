# Launcher — Conventions

How Launcher's code is written and reviewed. The contract it serves is
[`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| addressing | pure: the current session and a waiting prompt × (a prompt \| a session reported \| none could be opened) → what to hand to `Turns`, and whether to `ensure` | no |
| wire | builds Session Manager and Turn View on the link it is given, and connects every part: the one listener, the Addresser | no |
| live | wire again for each agent: the components on the current link, rebuilt when the person switches agent; and the adapters a setting swaps while srava runs (`Rechord`, `Repointer`, `Mute`, `Counted`), each holding its state under one lock or atomic, never calling out while holding it | no |
| main | configuration, logging, the one-instance lock, choosing the platform, the Tauri app's configuration, building the platform's parts, Prompt Builder and the agent's client, running the agent, applying each setting a person changes (`apply`) | yes |
| fakes | the substitutes Launcher's tests drive; dev only | no |

addressing, wire and live are the crate `connect`; main is `srava`; fakes is `fakes`.

Launcher adds nothing between two components but what the design's
connecting table says. A rule about what a component shows or sends
belongs to that component; how a screen looks is Surface's.

## Writing

- **The environment is read once, at start, into `Overrides`** (held by
  `nothing_but_configuration_reads_the_environment`, which names what it
  allows). A setting read later is one that can change under a running
  srava.
- **Each component is built once and nowhere else**: Prompt Builder in
  main, on the platform's parts; Agent Link's client in main, once per
  agent; Session Manager and Turn View on that client, in `Live` (through
  `wire`). Two of one component on one agent would be two views of it;
  the ones on an agent that was replaced are dropped, and what its link
  reports after reaches nobody.
- **A setting is applied by an arm of `apply`, and a part that must
  change while srava runs is behind an adapter that swaps it** (`Rechord`,
  `Mute`, `Live`), never rebuilt around Prompt Builder; the old part is
  stopped before the new one starts, and a report it makes afterwards
  reaches nobody (a generation checked on report, or a weak connection).
  A change that cannot be applied is told to the page with
  `Store.not_applied`, never panicked on or dropped: the saved value
  stays.
- **A new source of settings edits queues through `OnItsOwnThread`, never
  calls the store.** What a change waits on (the file, a helper, binds, an
  agent) must not be the main thread's, and two changes must not overlap.
- **The session is read when the prompt is handed on, from the last
  `watch` report**, never looked up afterwards. State can move between
  a prompt and its send.
- **A waiting prompt is a single slot.** A later one replaces it, as a
  turn's does in Turn View.
- **The main thread is only for window work;** anything else sent there
  is a thread that should have been named.
- **A new window of Surface's is, in the same change, its command in
  `build.rs`'s app manifest and its own `capabilities/<window>.json`
  granting only `allow-<window>`**; `tests/capabilities.rs` holds the
  builder's commands, the manifest's and the capabilities equal to
  Surface's window table. A command not granted is denied silently, and
  the page paints its empty state.
- **No capability grants `core:event:*`, and none grants a plugin.**
  Delivery is by evaluation, and a plugin is called from Rust, never by a
  page. Held by
  `mounted_the_bridge_listens_for_nothing_and_routes_only_its_own_kinds`
  and `mounted_each_window_may_call_only_its_own_command`.
- **Only what would make every prompt impossible ends srava at start**:
  no platform, no chord. Anything else is logged, and srava stays up
  without it.

## The binary

- **What the binary decides is a small pure function in its own module**
  (`directory`, `silenced`, `one_instance`), taking the
  environment as arguments so a test supplies it.
- **Platform wiring is `#[cfg(target_os = "…")]` on whole items**; the
  unsupported target gets a `start` that refuses, not a partial build.
- **A capability's `description` says what the window may do in one
  sentence**; JSON carries no comments, so no reference goes there.
- **A dependency that logs a person's words or the agent's messages is
  added to `SILENCED`**, which no logging setting overrides, and the
  test counting `SILENCED` changes with it.

## Changing

- **A new setting** is a field of Settings
  ([settings](../../settings/docs/conventions.md)) and, here, an arm of
  `apply` that acts on the running parts.
- **A new connection between components** starts in the design's
  connecting table. If it needs Launcher to decide something a person
  sees, it belongs in a component instead.
- **A new platform** is a platform crate behind Prompt Builder's world
  ports, chosen in main.

## Testing

- **Addressing is tested on the pure part**, with no agent or window.
- **A test is named for the guarantee it pins** (`addressing_…`,
  `mounted_…`, `one_instance_…`, `panic_…`, `silenced_…`).
- **A substitute reports through a `Line`**, never by calling a stored
  `Emit` itself. One place drops the lock before reporting.
- **A substitute's driving methods are named for what happens in the
  world** (`chosen.choose`), and its inspection methods for what was
  recorded (`prompts`, `sessions`, `ensured`). A test then reads as a
  timeline.
- **A surface substitute that only keeps what it was given is
  `Recorder<T>`** with the port implemented on it, not a new type.
- **`fakes` holds substitutes only, for the ports Launcher connects**;
  a value a test of another component builds lives with that
  component's tests.
- **`fakes` is only ever a dev-dependency.**
- **A value two components write is held equal by a test in the binary**
  (`tests/cadence.rs`, `tests/chords.rs`, `tests/agents.rs`), the one crate
  that sees both; neither component reads the other.
