# bento — Conventions

The one blessed way each recurring pattern is done, with its why. The conventions
every part of this repository shares are in the
[repository's conventions](../../docs/conventions.md).

## Writing the docs

- **Prose and tables first; notation only when prose would be ambiguous.**
  When a closed type is truly needed, write it as a minimal algebraic data type
  in a `text` block — `T = A | B`, `T { f : X }`. *Why*: the docs are read by
  people first; a formula earns its place only by removing a doubt.
- **Invariants are bold, numbered and named** (`I1 — outward`), and each is
  pinned by a named guard (`G1`). *Why*: code and tests refer to a property by
  name, and a property with no guard is an open assumption.
- **A fact about an external tool lives in `docs/reference/<tool>.md`**, with
  its source and the version or date checked. *Why*: the agents change
  often; a fact without a source cannot be checked again.

## Code

- **Parse at the edge into a type with one constructor** — `BoxName`,
  `EnvName`, `AbsPath`. Inside the core nothing re-checks them. *Why*: an
  invalid value cannot reach the Translator or the Runner. A validated type is
  for a value the protocol carries as its own field (a name, a path, a URL).
  Cross-field checks (unique names, reserved secrets, …) and rules on
  free-form spec values (a blank command, a skill path with no folder name)
  run in `Spec::check`, which reports every fault together rather than
  failing at the first.
- **One folder per job, in the order and with the I/O split design §3
  gives** (G9, G10). *Why*: a job's code is found in one place, and the pure
  part is what CI can test without agents.
- **Every failure a caller can act on is an `Error` variant**, never a message
  to parse. *Why*: a client matches on variants.
- **Protocol types are the source; the schema is generated, never edited**
  (G5). *Why*: one statement of the contract.
- **Protocol sum types are tagged with `kind`, camelCase** (serde
  `tag = "kind"`, `rename_all = "camelCase"`). *Why*: a reader matches on
  `kind` the same way for every protocol type.
- **`Transport` tags its variants `type`, not `kind`** — a deliberate
  divergence from the convention above. *Why*: it mirrors the MCP
  server-config convention the spec's readers already know.
- **A function that writes a path inside bento's home takes `&HomeLock` and
  gets every path from `HomeLock::home`**, so a write without the lock does not
  compile; a writer that takes only `&HomeLock` cannot write under one home's
  lock into another, while one that also took a `&Home` would compile and is
  forbidden by this convention (no guard yet). `Home::ensure` is the one
  bootstrap exception — it creates the home before a lock on it can exist. A
  lower-level writer (`fsx::write_atomic`, `install_npm`, `unpack_binary`)
  takes no lock itself; it writes only where its caller points it, and every
  caller that points it inside bento's home holds the lock first. *Why*: the
  lock (design §10) covers every path it is meant to protect, without
  requiring every I/O helper to know it is one.
