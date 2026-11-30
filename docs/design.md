# srava and bento — Design

This repository holds two programs intended to ship together. Each has its
own contract; this file holds only what spans both. Integration and combined
distribution are deferred (§3).

| part | is | contract |
|---|---|---|
| srava | an ACP client: how a person asks, and sees the answer | [`srava/docs/design.md`](../srava/docs/design.md) |
| bento | installs, configures and runs coding agents; managed over the bento protocol | [`bento/docs/design.md`](../bento/docs/design.md) |

Recurring patterns are in [`conventions.md`](conventions.md).

## 1. The governing rule

> **srava and bento meet only over published schemas: ACP for the session, the
> bento protocol for everything else.**

The integration boundary is the bento protocol, whose JSON Schema bento
publishes, never a composed bento command line. Its intended session path
has srava spawn the launch bento returns and speak ACP directly to the
agent; bento is not in that stream. Currently srava launches its configured
agent without bento (§3).

| invariant | statement | guard |
|---|---|---|
| **No shared code** | Neither side's Cargo workspace resolves a local package from outside its own folder, nor a package from this repository by git. | G-deps, `scripts/check-deps.sh` |
| **bento names no client** | srava may name bento, as the program it manages; bento serves any client. | G-name, `scripts/check-name.sh` |

## 2. Shape

```
AGENTS.md, docs/   what spans both
scripts/           the guards
srava/             the client: its own Cargo workspace, AGENTS.md, docs/
bento/             the agent manager: its own Cargo package, AGENTS.md, docs/
```

There is no root `Cargo.toml`: the sides share no crate, and each keeps its
own edition and lockfile. The toolchain (`rust-toolchain.toml`) and cargo
config (`.cargo/`) are shared.

## 3. Open assumptions

- **srava and bento are not tested together.** srava does not yet speak the
  bento protocol, and no test runs one against the other. Deferred: srava
  managing bento over the protocol, and a pair test.
- **They are not shipped as one install.** Deferred: an installer carrying
  srava, bento, and the Node runtime bento uses; bento installs the
  agents itself.
