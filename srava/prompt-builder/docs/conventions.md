# Prompt Builder — Conventions

How Prompt Builder's code is written and reviewed. The contract it
serves is [`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| gesture | one pure function: state × (`Press` \| `Taken` \| `Heard` \| `Typed` \| a message from the chat \| a pointer move \| the clock) → state × what to do | no |
| drawing | pure: pointer moves with ticks → `Stroke`s grouped into `Mark`s by temporal gaps, and whether they are meant | no |
| prompt | pure: a sealed gesture or chat message → `[ContentBlock]` | no |
| showing | pure: state → `Listening`, `Field`, `Drawing`, `[Permission]` | no |
| builder | holds the state under one lock, calls the ports, hands prompts on | yes |
| speech | the spoken source behind `Speech` (`utterance`, no device), over the microphone and the transcriber (`speech`) | `speech` only |
| process | run a subprocess with a deadline, draining both pipes; no port, no platform, no device | no |
| platform | the chord, capture, pointer, sounds and grants for one OS (`macos`, `hyprland`) | yes |

gesture, drawing, prompt, showing and builder are the crate `prompts`.

The builder decides nothing. A rule that is not in gesture, drawing,
prompt or showing is in the wrong place.

## Writing

- **A gesture's state keeps its own data**: the source, the snapshot,
  the words and the drawing live in the states that have them. A prompt
  without a snapshot, or words for a gesture not open, cannot be built.
- **A prompt is made by one sole constructor, from a sealed gesture, or
  a message from the chat.** Both are a `Sealed`, which only gesture
  makes; nothing else can make a prompt, so every prompt passed the
  gesture's rules.
- **A point carries the space it is in** — the capture's pixels or the
  screen's points — and the two do not mix without a conversion. A
  drawing placed in the wrong space points at the wrong thing.
- **The snapshot is taken on the down edge, stamped by the capture, and
  never taken again for the gesture.** One moment, by construction.
- **Words replace, never append.** Each `Words` is the whole of what was
  heard.
- **`stop` on `Speech` never discards:** it ends with a `Final`, with
  the words or with none. A stop that lost words would send nothing
  without saying so.
- **The prompt is ACP's `ContentBlock`s, in one order**: the words, the
  screens, each mark's region cut out, then the context. Nothing else
  is added. Several marks name each mark, its region and the speech
  during it in the context. A message from the chat is its words alone.
- **Each region cut out carries its mark in `_meta`, under srava's own
  key, written (`marked`) and read (`mark_of`) in `prompt` alone.**
  Whoever shows a prompt again reads a mark through `mark_of`, and a test
  that needs one builds it with `marked`, so the key has one writer and
  one reader.
- **What is waited for, and for how long, is a named constant on the
  side that knows it.** The wait for `Final` is per source: a
  transcriber needs time to correct itself, typing is already final.
  How small a drawing is not meant, and how large an image is sent, are
  measured, and the measurement is the constant's doc.
- **A gesture's words, screens, window titles and pointer positions
  never reach a log;** a prompt is logged by its id alone.
- **What a person gave redacts itself in `Debug`**, and a helper run is
  logged by its subcommand alone; the guards are in
  [`design.md`](design.md) §2 (`a_window_debugs_without_its_title`,
  `a_device_debugs_without_its_name`, …), not a list of types here.
- **A port's `stop` silences it**: nothing, `Lost` included, is reported
  after it returns. A new port with a `stop` does the same, so the thing
  that stopped it is never told of it.

## Speech

- **A device is reached only through a trait `utterance` defines**
  (`Microphone`, `Transcriber`), never a crate that builds native code.
  The source's rules then test with no device and no model.
- **What a device or a model does is a thin shell; every decision it
  makes is a pure function beside it** (`to_mono_16k`, `spoken`,
  `Criteria`), tested without the device or the model.
- **A source's open state is one `Option`** holding everything that
  exists only while open (`Spoken`'s `Session`), so "closed" cannot
  disagree with itself.
- **A source's worker thread is told to stop by an `AtomicBool`, and
  never joined** (`stopping`, `finished`). Whatever called `stop` must
  not wait.
- **A rate or duration a test would wait on is a constructor parameter**
  (`Spoken::with_cadence`); the constant is the default `new` passes.
- **A check whose real input is too large for a test is stated over a
  value a test can build** — `Criteria` pairs size and digest, so a
  fixture of four bytes exercises the rule and a test reads that `MODEL`
  is wired to the published pair.
- **The audio callback allocates no lock**; what cannot be handed
  over to the ring is dropped.
- **A dependency that could log what it carries is built with no logging
  backend** and noted in `Cargo.toml` beside it (`whisper-rs`).
- **`utterance`'s tests against substitutes of its own traits are in
  `tests/spoken.rs`**, the substitutes beside it in `tests/devices`; a
  step the thread takes before a test could reach it is tested beside
  that step, with its own substitute.

## Platform

- **A decision a platform part makes is a pure function beside its
  thread** (`Arbiter::step`, `bind_plan`), tested with no helper or
  compositor.
- **The platform is reached by adding a subcommand to
  `helper/main.swift`**, never a binding. It writes its result to stdout
  and fails with `fail(_, code)`.
- **Exit 2 (`REFUSED`) only for a grant a person must go and give; 1
  (`UNAVAILABLE`) for everything else.** A wrong 2 sends a person to
  grant what they already have.
- **The helper reports raw platform values; Rust converts them**, once,
  in `model`, where they are tested with no process.
- **Every helper run goes through `wait_bounded`** (or `reap` for the
  chord's long-lived helper). `Command::output()` is never used: it
  drains one pipe at a time.
- **Stdout on a clean exit is checked for emptiness**; an empty success
  is `Unavailable`, never an empty capture.
- **The Rust side of a helper call is testable without the helper** —
  the wire parser takes a `BufRead`, the crop result is a byte slice —
  and what needs the real helper lives in `tests/helper.rs`,
  `cfg(target_os = "macos")`, skipping without a grant.

## Changing

- **A new transition** is, in one change: an arm of gesture, a row of
  the table in [`design.md`](design.md) §3, and a test under the guard
  it serves.
- **A new thing sent to the agent** is a block in prompt, named in
  [`design.md`](design.md) §1, and is only what the person gave.
- **A new thing shown** is a field or variant of its screen's value,
  filled by showing, and named in [`design.md`](design.md) §1.
- **A new platform** is a new platform part behind the same ports;
  gesture, drawing, prompt and showing do not change.

## Testing

- **A rule is tested on gesture, drawing, prompt or showing**, with no
  device, driven by a timeline of inputs. Only what needs a device goes
  on the by-hand list.
- **Prompt Builder's guard prefixes** are `moment_…`, `chord_…`,
  `sealed_…`, `heard_…`, `nothing_added_…`, `in_capture_…`,
  `determinism_…` and `marked_…`; a test that pins none says what it pins
  in its name.
