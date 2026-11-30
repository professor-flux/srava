# Claude Code — reference

Facts about Claude Code that bento's design relies on. Source: the official
docs at `code.claude.com/docs`, read 2026-09-24. Re-verify on every Claude Code
version bump.

## Isolation

- `CLAUDE_CONFIG_DIR` overrides the configuration directory (default
  `~/.claude`): all settings, session history and plugins are stored under it
  (`env-vars`).
- With `CLAUDE_CONFIG_DIR` set, `.credentials.json` is kept under that
  directory, and the macOS Keychain entry is keyed to it, so a different
  directory reads a different login (`authentication`, Credential management).
- Personal MCP servers, OAuth session and trust decisions live in
  `~/.claude.json` (`claude-directory`). The docs do not state whether
  `CLAUDE_CONFIG_DIR` moves it. Observed (Claude Code 2.1.285, 2026-09-30): with
  `CLAUDE_CONFIG_DIR` set, `claude mcp list` reads MCP servers from
  `$CLAUDE_CONFIG_DIR/.claude.json`.
- Managed settings (`managed-settings.json`) are system-level and take
  precedence over everything; they cannot be overridden by user configuration
  (`claude-directory`, `settings`).

## One-shot prompt (`claude -p`)

- `claude -p "query"` takes the prompt as a positional argument
  (`cli-reference`, CLI commands table). The docs also note that "Only a
  leading `--dangerously-skip-permissions` or `--allow-dangerously-skip-permissions`
  routes to `daemon` this way; any other leading flag still starts an
  interactive session" — confirming a leading `--`-prefixed positional is
  parsed as an option, not the prompt.
- **A positional prompt is not safe even after a literal `--`.** The
  installed `claude` (commander) matches the first operand after `--` against
  its own subcommand names (`install`, `update`, `doctor`, `setup-token`,
  `mcp`, `plugin`), so `claude -p -- install` runs `claude install` instead of
  printing a response to the prompt `install`. bento gives Claude the prompt
  on standard input instead (`PromptArg::Stdin`; `oneshot.args` stays `["-p"]`
  with nothing appended), which never touches argv parsing at all.
  `code.claude.com/docs/en/headless` ("Pipe data through Claude"), read
  2026-09-30: "Non-interactive mode reads stdin, so you can pipe data in and
  redirect the response out like any other command-line tool", with the
  example `cat build-error.txt | claude -p 'concisely explain the root cause
  of this build error' > output.txt`, and "If Claude Code can't read stdin,
  for example because the process that started it disconnected its end,
  Claude Code prints a warning to stderr and continues with the prompt from
  the command line" — confirming print mode reads stdin and falls back to a
  command-line prompt only when stdin is unreadable.

## Credentials

- `ANTHROPIC_API_KEY`, when set, is used instead of a subscription login
  (`env-vars`).
- Supported credentials include Claude API keys, Bedrock, Vertex and Microsoft
  Foundry (`authentication`).
- Source: `code.claude.com/docs/en/env-vars.md` ("Authentication and Cloud
  Provider Selection Environment Variables"), read 2026-09-30. Every
  authentication or cloud-provider-selection variable on that page starts with
  `ANTHROPIC_` or `CLAUDE_CODE_` except one: `AWS_BEARER_TOKEN_BEDROCK`
  (Amazon Bedrock API key). bento scrubs the two prefixes plus that one exact
  name (I2, `registry.rs`), so every variable that page lists is removed from
  an agent's environment.

## Terms for products

- Products built on the Agent SDK should authenticate with an API key or a
  supported cloud provider; routing requests through Free, Pro or Max plan
  credentials on behalf of users is not permitted, and third parties may not
  collect, store or intermediate Claude.ai credentials (`legal-and-compliance`).
- Offering Claude Code in a product requires the Commercial Terms: the binary
  runs unmodified, and each end user authenticates with their own key or
  credentials, billed to them (`legal-and-compliance`).
- The Claude Code and Anthropic names may not be part of a product's own name
  or branding (`legal-and-compliance`).

## Not yet verified

- That skills under `$CLAUDE_CONFIG_DIR/skills` and `$CLAUDE_CONFIG_DIR/CLAUDE.md`
  are loaded when `CLAUDE_CONFIG_DIR` is set (bento A2).
- That `claude-agent-acp` honours `CLAUDE_CONFIG_DIR` like the CLI (bento A7).
- Whether the terms above permit a personal subscription sign-in in a tool the
  user runs for themselves (bento A8).
- That the `env-vars` page's list is exhaustive — a variable it does not
  document that Claude Code still reads is a possible gap in `ANTHROPIC_`/
  `CLAUDE_CODE_`/`AWS_BEARER_TOKEN_BEDROCK` coverage, checked only by the live
  G3 (bento A4).
- That `claude -p` with no positional prompt argument at all, only piped
  stdin, is accepted as the whole prompt: every documented pipe example pairs
  piped content with an explicit positional query (`cat file | claude -p
  "query"`); the docs do not show the positional argument omitted entirely.
  bento omits it (`oneshot.args` is `["-p"]`, nothing appended) and passes
  the prompt only on stdin; re-verify at the next version bump, ideally
  against a sandboxed run (bento A12, G7).
