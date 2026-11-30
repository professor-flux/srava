# Gemini CLI — reference

Facts about Gemini CLI that bento's design relies on. Source: the Gemini CLI
configuration docs (`google-gemini/gemini-cli`,
`docs/reference/configuration.md`), read 2026-09-30. Re-verify on every
version bump.

## Isolation

- `GEMINI_CLI_HOME` sets the root for user-level configuration and storage; the
  CLI uses the `.gemini` folder inside it. Default: the user's home, so
  `~/.gemini`.
- `~/.gemini` holds `settings.json` (with `mcpServers`), `GEMINI.md`, `.env`
  and other persistent state.

## `.env` loading (real `HOME`, not `GEMINI_CLI_HOME`)

- `docs/reference/configuration.md` (google-gemini/gemini-cli, read
  2026-09-30), "Environment variables and `.env` files": "The CLI
  automatically loads environment variables from an `.env` file. The loading
  order is: 1. `.env` file in the current working directory. 2. If not found,
  it searches upwards in parent directories until it finds an `.env` file or
  reaches the project root (identified by a `.git` folder) or the home
  directory. 3. If still not found, it looks for `~/.env` (in the user's home
  directory)."
- That `~` is the real, unredirected home directory, not `GEMINI_CLI_HOME`:
  the same page describes `GEMINI_CLI_HOME` only as "the root directory for
  Gemini CLI's user-level configuration and storage" (the `.gemini` folder),
  separately from this `.env` search, which names "the home directory" and
  "the user's home directory" without qualification. **Known leak (bento
  A9):** a `~/.env` in the operator's real home can still reach Gemini when no
  project `.env` is found, whatever `GEMINI_CLI_HOME` is set to; I2's scrub
  cannot close a leak that never passes through bento's environment build —
  Gemini reads the file itself. Checked only by the live G3.

## One-shot prompt (`gemini --prompt`)

- `docs/cli/cli-reference.md` (google-gemini/gemini-cli, read 2026-09-30):
  `--prompt`, alias `-p`, type `string` — "Prompt text. Appended to stdin
  input if provided. Forces non-interactive mode." It takes a value
  (`gemini -p "summarize README.md"`). bento passes the prompt as one
  `--prompt=<prompt>` argv element (`PromptArg::Equals`), which cannot be
  split into a separate flag-like argument. Whether `--prompt=value` is
  accepted alongside the space form is under "Not yet verified" below.

## ACP

- The ACP entry is the CLI itself, `gemini --acp` (see
  [`acp-registry.md`](acp-registry.md)).

## Credentials and cloud-provider selection

- `docs/reference/configuration.md` (read 2026-09-30) documents
  `GEMINI_API_KEY`, `GOOGLE_API_KEY`, `GOOGLE_APPLICATION_CREDENTIALS`,
  `GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_LOCATION` and `GOOGLE_GENAI_API_VERSION`
  among the environment variables Gemini CLI reads. bento scrubs the
  `GEMINI_` and `GOOGLE_GENAI_` prefixes (covering `GEMINI_API_KEY` and
  `GOOGLE_GENAI_API_VERSION`) plus the four exact names outside them:
  `GOOGLE_API_KEY`, `GOOGLE_APPLICATION_CREDENTIALS`, `GOOGLE_CLOUD_PROJECT`,
  `GOOGLE_CLOUD_LOCATION` (I2).

## Not yet verified

- That skills under `$GEMINI_CLI_HOME/.gemini/skills` are loaded, and whether
  `~/.agents/skills` in the operator's home is loaded too (bento A2, A3).
- That the configuration reference's variable list is exhaustive — a
  credential or cloud-provider variable it does not document is a possible
  gap in the `GEMINI_`/`GOOGLE_GENAI_` prefixes and the four exact names,
  checked only by the live G3 (bento A4).
- That `--prompt=value` is accepted alongside the documented space-separated
  `--prompt value` form: neither `cli-reference.md` nor `--help` spells this
  out. Indirect evidence only: the locally cached npm bundle at
  `@google/gemini-cli` 0.43.0 (`~/.npm/_npx/.../node_modules/@google/gemini-cli`,
  inspected 2026-09-30) defines `--prompt` as a yargs string `.option(...)`,
  and yargs accepts `--flag=value` for string options by default — but that
  bundle is version 0.43.0, not the registry's pinned 0.62.0, so this is only
  indirect evidence for the pinned version's behavior, not a verification of
  it (bento A12).
