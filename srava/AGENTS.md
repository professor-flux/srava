# Agent Instructions — srava

The baseline every agent follows is the repository root's
[`AGENTS.md`](../AGENTS.md). This file adds what holds inside `srava/`.

## Project-Local

srava is built as components ([`docs/design.md`](docs/design.md) §4): a
pair for srava as a whole and one pair per component, eight in all.

- **`docs/design.md` and `docs/conventions.md`** — the system contract: what
  srava is, its governing rule and system invariants, the components and the
  dependency rule between them, and the conventions every component shares.
- **`<component>/docs/design.md` and `<component>/docs/conventions.md`** — one
  pair per component, for its contract, its behaviour and its own patterns. A
  component's pair links up to the system contract and never restates it.

Each component is a folder of `srava/` — `agent-link/`, `session-manager/`,
`turn-view/`, `prompt-builder/`, `settings/`, `surface/`, `launcher/` —
holding its one `docs/` pair and its code: a single crate at the folder's
root, or several crates as subfolders. A change to one component stays inside
its folder.

A doc here carries no decision ids or dates, and is cited by path and
section, never by an id that can go stale.
