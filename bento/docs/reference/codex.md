# Codex — reference

Facts about Codex that bento's design relies on. Sources: the official Codex
docs (advanced configuration, `developers.openai.com/codex/skills`,
`developers.openai.com/codex/guides/agents-md`), read 2026-09-24 and
2026-09-30. Re-verify on every Codex version bump.

## Isolation

- Codex stores its local state under `CODEX_HOME` (default `~/.codex`):
  `config.toml`, `auth.json` when file-based credential storage is used,
  `history.jsonl`, and other per-user state such as logs and caches.
- In `CODEX_HOME`, Codex reads `AGENTS.override.md` if present, else
  `AGENTS.md`, as instructions for every repository (`agents-md`).
- Project-scoped `.codex/config.toml` and `AGENTS.md` are found by walking from
  the project root to the working directory, not through `CODEX_HOME`.
- User skills: the standard location is `~/.agents/skills`; the legacy
  `$CODEX_HOME/skills` is still supported (`skills`).
- Observed (codex-cli 0.159.2, 2026-09-30): with `CODEX_HOME` set, `codex mcp
  list` reads MCP servers from `$CODEX_HOME/config.toml`.

## One-shot prompt (`codex exec`)

- `codex exec --help` (codex-cli 0.159.2, 2026-09-30): `Usage: codex exec
  [OPTIONS] [PROMPT]`, a clap-based CLI with `[PROMPT]` a positional
  argument. clap treats a literal `--` as an argument terminator, so a
  prompt placed after one is always read as the positional argument rather
  than a flag.
- **`-` is a special prompt value, even after `--`.** The same `--help`
  text: "\[PROMPT\] Initial instructions for the agent. If not provided as
  an argument (or if `-` is used), instructions are read from stdin." So a
  prompt whose text happens to be exactly `-` would not be delivered
  literally by `PromptArg::AfterSeparator` — Codex would read stdin instead.
  bento avoids the special case entirely: Codex uses `PromptArg::Stdin`
  (`oneshot.args` stays `["exec"]` with no `[PROMPT]` argument at all), which
  the same text confirms reads the prompt from stdin whenever the argument is
  not provided.

## ACP

- The ACP entry is a separate adapter, `@agentclientprotocol/codex-acp`
  (see [`acp-registry.md`](acp-registry.md)).

## Not yet verified

- That `$CODEX_HOME/skills` is still loaded, and whether `~/.agents/skills` in
  the operator's home is loaded too (bento A2, A3).
- Non-interactive API-key sign-in (`OPENAI_API_KEY`, `codex login
  --with-api-key`).
- OpenAI's terms for offering Codex inside a product.
- Whether Codex reads a machine-wide config outside `CODEX_HOME`.
- That every credential or configuration variable Codex reads starts with
  `CODEX_` or `OPENAI_` (bento scrubs both prefixes, I2); a variable outside
  them is a possible gap, checked only by the live G3 (bento A4).
