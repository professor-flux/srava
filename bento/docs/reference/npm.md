# npm — reference

Facts about npm that bento's Installer relies on. Sources: the npm CLI docs
(v11) — `commands/npm-ci`, `configuring-npm/package-lock-json`,
`using-npm/config` — and `npm/npm-install-checks` 9.0.0 `lib/index.js` and
`lib/current-env.js`, checked 2026-10-01. Observations are from npm 11.15.0
on Linux x86_64, 2026-10-01.

## `npm ci`

- Needs an existing `package-lock.json`; when the lock and `package.json`
  disagree it exits with an error instead of updating the lock. It removes
  an existing `node_modules` first (`npm-ci`).
- `--ignore-scripts` runs no script from any `package.json` (`config`).
- Every `npm_config_*` environment variable is read as a config setting;
  `userconfig` defaults to `~/.npmrc` and `cache` to `~/.npm` (`config`).
- `fetch-timeout` bounds how long a single HTTP request may hang, default
  `300000` (5 minutes); `fetch-retries` bounds retries on a network failure
  or a 5xx, default `2` (`config`,
  https://docs.npmjs.com/cli/v11/using-npm/config).

## Lockfile

- `lockfileVersion` 3 is written by npm 9 and later (`package-lock-json`).
- Each `packages` entry records `version`, `resolved`, `integrity` (sha512
  SRI), `bin`, and, where they apply, `optional`, `os`, `cpu`, `libc` and
  `hasInstallScript`. A lock resolved on one platform lists every platform's
  optional packages with their `os`/`cpu`/`libc` (observed).

## Platform check (`npm-install-checks`)

- An entry installs when each of its `os`, `cpu` and `libc` lists admits
  the host: `["any"]` admits everything; no `!`-negated value may match;
  at least one plain value must match unless all are negated.
- The host's `libc` is `glibc` or `musl` on Linux and undefined elsewhere;
  an entry that names a `libc` is refused where it is undefined.

## Config file identity (observed)

- `npm_config_userconfig` and `npm_config_globalconfig` set to the same
  path fail before any command runs: `Exit prior to config file resolving
  | double-loading config "<path>" as "global", previously loaded as
  "user"`.

## Integrity failures (observed)

- A tampered `integrity` on a **required** package fails `npm ci` with
  `EINTEGRITY`.
- A tampered `integrity` on an **optional** package is retried, then the
  package is skipped, and `npm ci` exits 0. So an exit status of 0 does not
  mean every locked package is installed; bento checks the tree itself.

## The five agents' packages at their pins (observed 2026-10-01)

- Every lock entry resolves from `https://registry.npmjs.org/` with a sha512
  integrity.
- Install scripts: `@anthropic-ai/claude-code` (`postinstall: node
  install.cjs`, which links `@anthropic-ai/claude-code-<platform>/claude` to
  `bin/claude.exe`), and, optional under `@google/gemini-cli`, `node-pty`
  and `@github/keytar`. No other package has one.
- Claude's native binary is `claude` at the root of
  `@anthropic-ai/claude-code-linux-x64` and `-darwin-arm64`.
- Installed with `npm ci --ignore-scripts`, each agent's interactive
  program answers `--version` (Claude from its platform package), and both
  ACP adapters' bins resolve. Gemini and Codex write into `HOME` even for
  `--version`.
