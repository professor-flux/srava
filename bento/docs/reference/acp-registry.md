# ACP registry — reference

Facts about the ACP agent registry that bento's registry relies on. Source:
`github.com/agentclientprotocol/registry` at `4d35a52` (2026-09-30),
`FORMAT.md` and each `<id>/agent.json`.

## Format

- One `agent.json` per agent: `id`, `version`, and a `distribution` of kind
  `binary` (per-platform `archive`, `sha256`, `cmd`, `args`), `npx` (`package`,
  `args`) or `uvx`.
- The entry describes the ACP entry point only — not the interactive or
  one-shot command, nor where the agent keeps its configuration.
- `quarantine.json` lists agents failing the registry's checks.

## The five agents at `4d35a52`

| bento agent | registry id | ACP entry |
|---|---|---|
| Claude | `claude-acp` 0.84.0 | npx `@agentclientprotocol/claude-agent-acp@0.84.0` |
| Codex | `codex-acp` 2.0.1 | npx `@agentclientprotocol/codex-acp@2.0.1` |
| opencode | `opencode` 1.18.33 | binary, `opencode acp`, sha256 per platform |
| Gemini | `gemini` 0.62.0 | npx `@google/gemini-cli@0.62.0 --acp` |
| Copilot | `github-copilot-cli` 1.0.89 | npx `@github/copilot@1.0.89 --acp` |

None of the five is quarantined.
