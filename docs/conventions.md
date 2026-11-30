# Conventions

What every part of this repository follows. Each part's own
`docs/conventions.md` adds its patterns and links here.

- **Each part keeps its own `AGENTS.md` and `docs/` pair**, holding only its
  local rules and linking up rather than restating. The baseline is vendored
  once, in the root `AGENTS.md` (G-baseline, `scripts/check-baseline.sh`, run
  locally). Why: agents load every `AGENTS.md`/`CLAUDE.md` from the working
  directory up, so a second copy loads twice.
- **The toolchain is pinned in the root `rust-toolchain.toml`**; CI installs it
  from there. Why: rustup finds it from either part, so they cannot drift.
- **One CI workflow per part, filtered to its paths**, and `boundary.yml`,
  unfiltered, for the guards. Why: a change to one part does not start the
  other's runners, and nothing can cross the boundary unchecked.
- **CI actions are pinned by commit**, the tag beside it; the token is
  read-only; every job has a timeout.
- **Pushes and pull requests run CI on Linux only; the macOS and Windows legs
  run when a workflow is dispatched by hand**, either or both, before merging
  platform code or shared code that touches files, paths or processes, and
  before a release. Why: keep routine CI focused on the shared core while
  explicitly checking platform behavior on the relevant host. Public source
  publication does not expand the supported platforms.
- **A guard that spans both parts is a script in `scripts/`**, runnable
  locally, run by `boundary.yml` unless it needs this machine. Why: the root
  has no crate to hold a test.
- **Third-party material is attributed in root `THIRD_PARTY.md`**, with
  required notices retained beside included source and assets. Why: keep
  upstream terms distinct from the original project's Apache-2.0 license.
