# GitHub Copilot CLI — reference

Facts about Copilot CLI that bento's design relies on. Sources: GitHub Docs —
"GitHub Copilot CLI configuration directory", "Adding agent skills for GitHub
Copilot CLI", "Adding custom instructions for GitHub Copilot CLI" — read
2026-09-30. Re-verify on every version bump.

## Isolation

- Configuration, session history, logs and customizations live in `~/.copilot`,
  or in `COPILOT_HOME` when set.
- That directory holds `config.json`, `copilot-instructions.md`, `skills/`,
  `agents/`, `hooks/` and `extensions/`; MCP servers are in `mcp-config.json`.
- Personal skills: `skills/<name>/SKILL.md` in that directory. Personal
  instructions: `copilot-instructions.md` there, plus `instructions/*.instructions.md`.

## One-shot prompt (`copilot --prompt`)

- `copilot --help` (copilot-cli 1.0.89, 2026-09-30): `-p, --prompt <text>` —
  "Execute a prompt in non-interactive mode (exits after completion)". It
  takes a value. bento passes the prompt as one `--prompt=<prompt>` argv
  element (`PromptArg::Equals`), which cannot be split into a separate
  flag-like argument. Whether the `--prompt=value` form itself (as opposed to
  the space-separated `--prompt value` the `--help` text shows) is accepted
  is under "Not yet verified" below.

## ACP

- The ACP entry is the CLI itself, `copilot --acp`, package `@github/copilot`
  (see [`acp-registry.md`](acp-registry.md)).

## Not yet verified

- The full set of credential variables it reads. bento scrubs the `COPILOT_`
  prefix (covering `COPILOT_GITHUB_TOKEN`) plus `GH_TOKEN` and `GITHUB_TOKEN`
  by exact name (I2); a credential variable outside those is a possible gap,
  checked only by the live G3 (bento A4).
- That the `--prompt=<value>` form (as opposed to the space-separated
  `--prompt <value>` the `--help` text shows) is accepted: `--help` does not
  say which forms `-p, --prompt <text>` takes, and this has not been checked
  against official docs or a sandboxed run (bento A12).
- The one-shot command bento actually uses (`copilot --prompt=<prompt>`,
  `PromptArg::Equals`) end to end (bento G7).
