# Contributing

srava is in active development. Bug reports, documentation fixes and
focused improvements are welcome. For security-sensitive reports, read
[SECURITY.md](SECURITY.md) before opening an issue.

## Find the right part

There is no root Cargo workspace:

- `srava/` contains the ACP client and its frontend.
- `bento/` contains the agent-management program.

Read [AGENTS.md](AGENTS.md), the [repository design](docs/design.md) and
[conventions](docs/conventions.md), then the part's own instructions and
`docs/` pair. Each srava component also has its own contract. Discuss
behavioral changes before implementing them; update the relevant contract
in the same change.

## Development setup

The root `rust-toolchain.toml` pins Rust. Follow the
[srava build guide](srava/README.md#building) for native dependencies and
frontend setup. The frontend needs Node.js 22+; use `npm ci` in
`srava/surface/app/` to install its locked dependencies.

For bento, run Cargo from `bento/`. Tests that actually install an npm-based
agent also need Node.js and npm; live checks may need agent accounts and
network access. Do not put credentials in fixtures or issue reports.

## Checks

Run the checks for the files you change. From `srava/`, the Rust checks are:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo deny check
```

`cargo deny` requires the cargo-deny tool. The existing
[CI workflow](.github/workflows/srava.yml) also runs the frontend checks.
From `srava/surface/app/`:

```sh
npx playwright install webkit
npm run check
npm test
npm run build
```

See the [build guide](srava/README.md#building) for the Chromium fallback
when WebKit cannot run locally. From `bento/`:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

For cross-part changes, run these guards from the repository root
(the dependency guard needs `jq`):

```sh
scripts/check-deps.sh
scripts/check-name.sh
```

`scripts/check-baseline.sh` compares the vendored instructions with the
maintainer's local `~/Work/config/AGENTS.md`; it is not a contributor setup
requirement. Keep the vendored baseline unchanged.

Tests involving a screen, microphone, shortcuts or real agents require a
suitable machine. Report what you checked and what you could not run.
Platform checks on macOS and Windows are currently dispatched manually in
CI; a Linux pass alone does not verify macOS behavior.

## Prepare a pull request

- Keep the change focused and follow the surrounding code's patterns.
- Explain the problem, resulting behavior and verification performed.
- Add a regression test for changed behavior; documentation-only changes
  need factual and link review rather than tests that assert prose.
- Regenerate generated frontend files using their documented commands;
  do not edit them by hand.
- Keep plans, run logs and scratch files in ignored `.superpowers/`,
  outside canonical `docs/`.
- Remove credentials, private screenshots and personal data from reports.

Original contributions are submitted under the project's
[Apache-2.0 license](LICENSE). Identify copied material and preserve its
upstream notices; see [THIRD_PARTY.md](THIRD_PARTY.md).
