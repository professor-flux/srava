# Agent Link — Conventions

How Agent Link's code is written and reviewed. The contract it serves is
[`design.md`](design.md); what every component shares is in
[`../../docs/conventions.md`](../../docs/conventions.md) and is not
repeated here.

## Where things go

| part | holds | touches the world |
|---|---|---|
| `link` | the contract: `AgentLink`, `Event`, `Reply`, `Raw`, and ACP's types re-exported | no |
| `naming` | pure functions: what arrives, named; what leaves, written | no; logs at `debug` |
| `select` | which agent to run, from a configured name | no |
| crate root (`Client`) | the one connection and what is held around it; runs it and reports | yes |

## How Client decides

`Client` decides what to answer or drop when reading, writing or
spawning fails, and whether `Ready` and `Left` were already settled,
rather than deciding in `naming`: each needs the connection, a
responder, or held state that a pure function cannot hold. Each such
decision, and its log level, is commented where it is made.

A new decision of this kind is made in `Client` and commented at its
call site, in the same change.

## Writing

- **Every message the agent sends is read untyped, through one
  catch-all, and named in one pure function.** The library's typed
  handlers drop what they cannot parse.
- **Every message srava sends is written by one serialiser from the
  schema's unions; no method name is spelled out.** A case per method
  drifts from the schema.
- **A report is made the moment its message is read, never from a task
  of its own.** A task rejoins the order wherever the executor puts it.
- **Reports made before `start` are held, and delivered in order when it
  runs.** The connection can open before anything listens.

## Dependencies

- **The schema is pinned `=1.5.0`, default features only.** The schema
  says an unstable feature may change at any point.
- **The connection runs on the library's `async-io` executor; nothing
  here awaits a `tokio` future.** Two executors in one process are safe
  only while neither waits on the other.

## Changing

- **A new request srava sends, or notification**, needs no change here:
  the schema's union carries it.
- **A new request the agent may make that srava answers** is, in one
  change: a variant of `Event`, an arm of `Client::asked`, a row of
  [`design.md`](design.md) §3, and a test under the guarantee it serves.
- **A new schema version** moves the pin and re-runs every test; what
  no longer reads arrives `Unnamed`.

## Testing

- **A test is named for the guarantee it pins** (`carried_…`,
  `consent_…`, `in_order_…`, `one_reply_…`, `nothing_is_reported_after_left`,
  [`design.md`](design.md) §2); a test that pins none says what it pins in its name.
- **What needs the connection is tested against a scripted agent over
  the library's in-memory channel** (`tests/link.rs`); what is pure, or
  reads `Client`'s private state, is a unit test in `src/`, except that
  an integration test may read that state through `Client`'s `Debug`.
