# opencode — reference

Facts about opencode that bento's design relies on. Sources: `opencode.ai/docs/config`
and `opencode.ai/docs/rules` (read 2026-09-30), `opencode.ai/docs/skills`
(read 2026-10-01), and issues anomalyco/opencode #7003 and #11534.
Re-verify on every version bump.

## Isolation

- Global config lives in `~/.config/opencode` (the XDG config directory), with
  plural subfolders: `agents/`, `commands/`, `skills/`, …
- `OPENCODE_CONFIG_DIR` adds a directory searched after the global config and
  `.opencode`; it does not replace `~/.config/opencode`. With it set, the global
  `AGENTS.md` is ignored (#7003, #11534).
- Rules: `AGENTS.md`/`CLAUDE.md` walking up from the working directory, then
  `~/.config/opencode/AGENTS.md`, then `~/.claude/CLAUDE.md` unless disabled.
- Global skills are read from `~/.config/opencode/skills`, `~/.claude/skills`
  and `~/.agents/skills` (`opencode.ai/docs/skills`, read 2026-10-01: "Global
  agent-compatible: `~/.agents/skills/<name>/SKILL.md`").

## One-shot prompt (`opencode run`)

- `opencode run --help` (opencode 1.18.33, 2026-09-30): `opencode run
  [message..]`, a yargs-based CLI with `message` a positional array
  (`[array] [default: []]`). yargs treats a literal `--` as an argument
  terminator, so bento passes the prompt after one
  (`PromptArg::AfterSeparator`), keeping it a single positional argv element
  that cannot be read as a flag.

## ACP

- The ACP entry is the CLI itself, `opencode acp` (see
  [`acp-registry.md`](acp-registry.md)).

## Not yet verified

- That sign-in and sessions live under the XDG data and state directories
  (bento §5).
- Which reads from `~` happen whatever `XDG_CONFIG_HOME` says (bento A3).
- That the provider key names bento scrubs by exact name — `ANTHROPIC_API_KEY`,
  `GEMINI_API_KEY`, `GITHUB_TOKEN`, `GOOGLE_API_KEY`, `OPENAI_API_KEY`,
  `OPENROUTER_API_KEY` — cover every provider opencode can read a key for;
  `OPENCODE_CONFIG`, `OPENCODE_CONFIG_CONTENT` and `OPENCODE_CONFIG_DIR` are
  covered by the `OPENCODE_` prefix instead (I2). A variable outside these is
  a possible gap, checked only by the live G3 (bento A4).
