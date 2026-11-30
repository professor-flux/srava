# bento — Design

## 1. Role & scope

bento sets up five coding agents — Claude Code, Codex, opencode, Gemini CLI
and GitHub Copilot CLI — from one agent-neutral spec, installs them, and runs
them.

- **Install** each agent at a version pinned in bento's registry (§5, §7).
- **Translate** a spec — MCP servers, skills, instructions, and the names of
  the secrets they need — into each agent's own configuration inside a
  **box**: a private home bento owns (§4, §6, §8).
- **Run** an agent from a box: interactive (its own terminal UI), one-shot
  (one prompt, then exit), or ACP (its ACP entry point on stdio, for any ACP
  client) (§9).
- **Managed over a typed protocol.** Every operation is a JSON-RPC request
  with a published JSON Schema (§10). The `bento` CLI is one client of it;
  any other program is another.

**Out of scope, deliberately:**

- **The agent loop.** bento hands the caller a launch and is gone once the
  agent starts; it never relays ACP, so the client talks to the agent
  directly.
- **The client's job** — how a turn begins and how its answer is shown.
- **Confinement** — the box separates configuration only, not what an
  agent's tools can read or write (deferred, §11).
- **Model usage** — each agent signs in inside the box with the user's own
  account; bento never routes or resells usage.

## 2. Governing invariant

**A box is the whole setup bento gives an agent, and bento's writes stay inside
bento's home.**

```text
Box { generated : Files   -- written by bento from the spec; bento owns them
      state     : Files }  -- written by the agent: sign-ins, sessions, history
```

- **I1 — outward (G1).** Neither bento nor any agent it runs writes into the
  operator's own agent setup. What an agent writes in the project workspace is
  the project's.
- **I2 — pointed (G2, G3).** Each configuration location an agent reads is
  redirected into its box through that agent's own variable (§5, §8). One
  that cannot be redirected is a known leak (A3, A9).
- **I3 — state survives (G8).** Translating again rewrites `generated` only; a
  sign-in or session the agent wrote is unchanged.
- **I4 — secrets by name (G4; the `Value` type).** A spec holds only secret
  names; no secret value is written into any file bento generates.
- **I5 — typed contract (G5).** Every operation is a protocol request; the CLI
  calls the same typed core, and the published schema is generated from its
  types.

**`HOME` is kept; each agent's own variables are redirected.** Replacing
`HOME` would close paths nobody has found yet, but it breaks the tools that
live under it — rustup, mise shims, `cargo` in the agent's shell. What that
leaves open is named and guarded (A3, G2); I1 stays strict.

## 3. Shape

bento is one Rust crate and one binary, with one folder per job:

| folder | job | does I/O | § |
|---|---|---|---|
| `contract/` | names, the spec, errors, protocol types, the schema | no | §4, §10 |
| `agents/` | the registry, pinned lockfiles, platforms, environment rules | no | §5 |
| `store/` | bento's home: layout, lock, atomic writes, secrets | disk | §6 |
| `install/` | the Installer | network, disk, `npm` | §7 |
| `serve/` | `bento serve` and one function per method (`core`) | stdio | §10 |
| `boxes/` | the Translator — deferred | disk | §8 |
| `launch/` | the Runner — deferred | exec | §9 |
| `main.rs` | the CLI: parses `bento …`, reads `secrets set`'s value from stdin, prints replies | stdio | §10 |

```text
contract  ←  agents  ←  store  ←  install  ←  serve

Installer  : Agent → Installed                      -- install/
Translator : Spec × Agent → Files                   -- boxes/
Runner     : Installed × Mode × Workspace → Launch  -- launch/
```

A folder imports only folders to its left, outside tests (G10). A folder is
created when its job is built, never empty.

**Only `main.rs`, `store/`, `install/` and `serve/` (and `boxes/`, `launch/`
when built) do I/O.** `contract/` and `agents/` are pure: validating a spec,
looking up an entry, building an environment and building a `Launch` are
functions over values. G9 rejects the forms an accidental read, write,
process, network or terminal call takes there; it is a list of forms, not a
proof.

**Split rule.** A folder becomes its own crate when bento passes about 10k
lines or build time hurts, along that folder's boundary. Until then one crate
keeps one `Cargo.toml`, one test command and one doc pair.

bento runs `npm` to install the npm-distributed agents; it comes from `PATH`
until the distribution package pins it (deferred). bento downloads a binary
agent itself.

## 4. The spec — `contract/spec.rs`

What a box gives every agent, written once and agent-neutral. The protocol
carries it as a typed value; on disk it is `spec.json` in the box's folder,
validated against the same schema.

```text
Spec      { mcp : [McpServer], skills : [Path], instructions : [Path] }
McpServer { name : ServerName, transport : Transport }
Transport = Stdio { command : Text, args : [Text], env : Map EnvName Value }
          | Http  { url : HttpUrl, headers : Map Text Value }
Value     = Literal Text | Secret EnvName
```

- **A secret appears only as `Secret NAME`** (I4); its value reaches the agent
  at launch (§9).
- **A skill is a folder holding a `SKILL.md`**, in the Agent Skills format all
  five agents read, listed by path because it may hold scripts.
- **An instruction is a Markdown file that always applies**; there are no
  per-path globs.
- **Translation copies skills and instructions into the box**, so a box does
  not depend on where its sources live; an edited source reaches the agents
  on the next apply.
- **Names are parsed at the edge.** Each validated name or path
  (`contract/names.rs`) has one constructor, so an invalid value cannot reach
  `Spec::check`. An `AbsPath` is absolute with no `..` component, so a path
  in a spec cannot climb out of where it points; an `EnvName` is
  `[A-Z_][A-Z0-9_]*`; a `ServerName` is 1–64 letters, digits, `_` and `-`,
  starting with a letter or digit.
- **`Spec::check` is pure and reports every fault together:**
  `DuplicateServer`, `DuplicateSkill`, `EmptyCommand` (a stdio server with a
  blank command), `ReservedSecret` (a secret named like any agent's root
  variable), `AgentVariable` (a secret named like a variable any agent's
  `scrub` list or prefixes cover — its own sign-in or configuration, e.g.
  `GOOGLE_CLOUD_PROJECT`, `CLAUDE_CODE_*` — since a forwarded secret reaches
  every agent; a root variable is only `ReservedSecret`) — the caller passes
  `registry::reserved()` — and `InvalidSkillPath` (no folder name to use as
  the skill's name).
- **Two faults need the filesystem** and are found when a spec is applied:
  `MissingPath` and `SkillNameMismatch` (a `SKILL.md` declaring a name other
  than its folder's).

**Not in the spec, deliberately:** subagents, commands, hooks, model choice,
permissions. Each is shaped differently in every agent; each is added when a
real need shows up.

## 5. The agents — `agents/`

bento keeps its own registry: data compiled into bento, one entry per agent,
pinned.

```text
Agent    = Claude | Codex | Opencode | Gemini | Copilot
Registry : Agent → Entry                          -- total
Entry    { packages : [Package], interactive : Cmd, oneshot : Cmd,
           oneshot_prompt : PromptArg, acp : Cmd,
           roots : [(EnvName, RelPath)], scrub : [EnvName],
           scrub_prefixes : [Text] }               -- RelPath: under the box's home/
Package  = Npm    { name, version, integrity, lock }  -- npm's sha512; lock: the checked-in lockfile
         | Binary { name, version, per platform: url, sha256 }
Bin      = Npm Text                                -- node_modules/.bin/<name>
         | Native { per platform: path }           -- a file in the install folder
Cmd      { package, bin : Bin, args }              -- a bin inside one of the entry's packages
PromptArg = AfterSeparator | Equals Text | Stdin
OneShot  { argv : [Text], stdin : Option Text }
oneshot  : Entry × Text → OneShot
```

- **`Agent` is closed and the registry is total**: `entry`'s match over
  `Agent` is exhaustive, so an agent without an entry cannot be named. Each
  entry's own data — roots, scrub lists, commands, bins, locks — is checked
  by unit tests (§12).
- **`scrub` removes exact names; `scrub_prefixes` removes every inherited
  variable under a prefix** (I2), so a credential outside the exact list — a
  new Bedrock, Vertex or Foundry variable, say — still cannot reach the
  agent. Roots are set after scrubbing, so a root sharing a prefix is always
  restored. Each agent's names and prefixes are sourced in its reference
  file.
- **The one-shot prompt can never be read as a flag or a subcommand.**
  `AfterSeparator` appends `["--", prompt]`; `Equals(flag)` appends one
  `flag=prompt` element; `Stdin` leaves argv unchanged and returns the prompt
  as `OneShot.stdin`. opencode uses `AfterSeparator`, Gemini and Copilot
  `Equals("--prompt")`, Claude and Codex `Stdin` — each has a parsing quirk
  that makes a positional prompt unsafe even after `--`
  ([`claude-code`](reference/claude-code.md), [`codex`](reference/codex.md)).
- **`OneShot.stdin = None` means the agent's standard input is closed or
  empty.** The launch step (deferred, §9) must never pass the caller's
  stdin through in one-shot mode, since Gemini appends stdin to a
  `--prompt` value
  ([`gemini-cli`](reference/gemini-cli.md), G7).
- **Versions come from the ACP registry** where it lists the agent
  ([`reference/acp-registry.md`](reference/acp-registry.md)). An npm
  package's lock is checked into bento
  (`registry/npm/<name>@<version>.lock.json`, written by
  `scripts/lock-npm.sh` when a pin moves); `npmlock.rs` reads it.
- **opencode, Gemini and Copilot are one package each**, giving both the CLI
  and the ACP entry. **Claude and Codex are two**: the CLI and an ACP adapter
  that embeds its own copy of the agent (A6).
- **Pins move only by a change to the registry file**; bento never resolves
  `latest`. A bump is re-verified by a local G6 run before it lands.
- **Platforms:** Linux x86_64 and macOS arm64.

**The agent's environment is inherited, then adjusted, in order:**

1. **Scrub** — the entry's `scrub` names and every variable under its
   `scrub_prefixes` (I2).
2. **Add** — the secrets the spec names; none is named like a variable an
   entry scrubs (`AgentVariable`, §4), so a secret does not change an
   agent's own sign-in or settings — as far as the scrub lists are complete (A4).
3. **Point** — the entry's `roots` into the box, last, so a root always
   points into the box whatever the secrets are. A secret named like a root
   is also rejected at apply (`ReservedSecret`, §4).

Every mode uses this one environment and differs only in its command, so all
three see the same configuration by construction. **It is inherited, not
built from an allowlist**, so the tools in the agent's shell keep working;
the cost is that a credential variable the entry does not list reaches the
agent (A4, G3).

**opencode's data is redirected too.** opencode keeps sign-ins and sessions
under the XDG data paths, so its runs also point `XDG_DATA_HOME`,
`XDG_STATE_HOME` and `XDG_CACHE_HOME` into the box (I1). Before that, mise's
own directory variables (`MISE_DATA_DIR`, `MISE_CONFIG_DIR`,
`MISE_STATE_DIR`, `MISE_CACHE_DIR`, [`reference/mise.md`](reference/mise.md))
are pinned, only when unset, to where they resolve for the caller, so
mise-managed tools in opencode's shell still resolve. Other XDG-based tools
see the box's folders (A5).

## 6. bento's home — `store/`

bento's home is `~/.bento`, or `BENTO_HOME`; a path that is not UTF-8 is an
`Io` error, never converted to another path. bento writes nowhere else (I1).

```text
~/.bento/                     owner-only, even when it already existed
  lock                        held by every mutating request (§10)
  agents/<agent>/<package>@<version>/
                              installs, shared by every box (§7)
  agents/.staging/            an install being assembled; cleared by the next install
  tools/                      npm's cache, its two empty config files and its tmp dir (§7)
  secrets                     name → value; owner-only
  boxes/<name>/
    spec.json                 the box's spec (§4)
    home/                     the agent roots (§8): generated files + agent state
    work/                     the Default workspace for this box
```

- **A box is created by an apply naming it** (§10). A `BoxName` is at most 64
  lowercase letters, digits and dashes, starting with a letter or digit, so
  it cannot reach outside `boxes/` or be read as a flag.
- **`generated` is exactly what translation writes**: the MCP entries bento
  merges into each agent's files, recorded per box and removed when they leave
  the spec, plus its instruction files and skill folders. Everything else under `home/` is agent state,
  which bento never writes or deletes except by deleting the box (I3).
- **Sign-ins belong to a box.** Each agent signs itself in, in interactive
  mode inside the box, with the user's own account; two boxes may use
  different accounts. bento never reads or passes on a credential an agent
  stored. There is no login mode.
- **Secrets belong to bento's home.** A spec names what it needs; a named
  secret that is not set fails the launch with `MissingSecret`. The secrets
  file stays owner-only after every write. No function returns a value to a
  protocol caller; `secrets::load` is for the launch step.
- **Deleting a box deletes its folder**, sign-ins included; nothing outside
  the box refers to it.
- **Every file bento writes here goes to a temporary file, then is renamed
  into place** (`fsx::write_atomic`) — installs, `secrets`, `spec.json`,
  generated files — so a crash never leaves a half-written file.
- **A write inside bento's home holds `&HomeLock` and takes its paths from
  it**, so a write without the lock does not compile — except
  `Home::ensure`, which creates the home before a lock on it can exist
  (conventions). A writer that takes only `&HomeLock` cannot write under one
  home's lock into another; one that also took a `&Home` would compile, and
  this convention forbids it (no guard yet).

## 7. Install — `install/`

- **Installs are shared by every box and immutable once complete.** A package
  is assembled under `agents/.staging/`, checked, then renamed to
  `agents/<agent>/<package>@<version>/`; a partial install is never used, and
  the next install clears whatever a crash left staged.
- **Install is an explicit request.** Preparing an agent that is not
  installed fails with `NotInstalled`; a launch never downloads.
- **Every package installs with its digest checked.** A binary is downloaded,
  checked against its `sha256`, then unpacked; nothing is unpacked from bytes
  that do not match. An npm package installs from its checked-in lock (§5),
  whose top-level entry carries the registry's own `integrity` and every
  other entry a sha512 `integrity` from registry.npmjs.org.
- **An npm install runs no package code.** npm runs as
  `npm ci --ignore-scripts` with the operator's npm configuration removed
  (`npm_env`): no `npm_config_*` variable is inherited; `userconfig` and
  `globalconfig` are two distinct empty files in bento's home (npm refuses to
  load one file as both); its cache and `TMPDIR` are in bento's home; its
  registry is registry.npmjs.org; `fetch-timeout` (300000 ms) and
  `fetch-retries` (2) are set to npm's documented defaults, replacing any
  operator value ([`reference/npm.md`](reference/npm.md)). A binary an npm
  package would put in place with its own install script is started from the
  platform package that ships it (`Bin::Native` — Claude).
- **An install is checked against its lock, not npm's exit status**: npm
  skips an optional package whose integrity fails and still succeeds. Every
  lock entry npm's own platform rule gives the host must be present at its
  locked version, and every command's bin must exist, before the install is
  renamed into place.
- **A download cannot hang forever**: a 30-second connect timeout and a
  15-minute global timeout, so a stalled connection cannot hold the
  `HomeLock` indefinitely.
- **The Runner starts an agent by the absolute path of its installed bin**,
  never through `PATH`.

## 8. Translation — `boxes/` (deferred)

Each box has a `home/` laid out like a user's home. Each agent's root
variable points inside it, and bento writes each agent's files there in
that agent's own documented format.

| agent | variable → root | MCP | skills | instructions |
|---|---|---|---|---|
| Claude | `CLAUDE_CONFIG_DIR` → `home/.claude` | bento → `.claude.json` | bento → `skills/` | bento → `CLAUDE.md` |
| Codex | `CODEX_HOME` → `home/.codex` | bento → `config.toml` | bento → `skills/` | bento → `AGENTS.md` |
| Gemini | `GEMINI_CLI_HOME` → `home` (reads `home/.gemini`) | bento → `settings.json` | bento → `skills/` | bento → `GEMINI.md` |
| Copilot | `COPILOT_HOME` → `home/.copilot` | bento → `mcp-config.json` | bento → `skills/` | bento → `copilot-instructions.md` |
| opencode | `XDG_CONFIG_HOME` → `home/.config` | bento → `opencode/opencode.json` | bento → `opencode/skills/` | bento → `opencode/AGENTS.md` |

Facts per agent: [`claude-code`](reference/claude-code.md),
[`codex`](reference/codex.md), [`gemini-cli`](reference/gemini-cli.md),
[`copilot-cli`](reference/copilot-cli.md), [`opencode`](reference/opencode.md).

**bento translates itself, with no third-party translator.** Each agent's
MCP entries are rendered by a pure function from the spec into that
agent's documented form and merged into its file; bento owns those
entries, not the file, so a sign-in or setting the agent wrote survives
an apply (I3). No renderer receives a secret value (I4): each writes the
agent's own read-from-environment form for a secret's name. *Why not a
translator such as APM*: run per agent it removes other agents' servers;
under `CLAUDE_CONFIG_DIR` it never prunes Claude's removed servers
([microsoft/apm#3127](https://github.com/microsoft/apm/issues/3127)); it
writes a secret form Codex does not read, cannot configure opencode's MCP,
and makes network calls; bento would write three of five formats itself
anyway.

**opencode is redirected through `XDG_CONFIG_HOME`**, not
`OPENCODE_CONFIG_DIR`: that variable adds a directory alongside the
operator's `~/.config/opencode` rather than replacing it.

## 9. Running — `launch/` (deferred)

```text
Mode      = Interactive | OneShot Prompt | Acp
Workspace = Project AbsPath | Default          -- Default = boxes/<name>/work
prepare   : Box × Agent × Mode × Workspace → Result Launch Error
Launch    { program : AbsPath, args : [Text] }  -- opaque to the caller
```

**Every mode goes through one `Launch`.** `prepare` checks everything, then
returns bento's own binary with private arguments naming box, agent, mode and
workspace. The caller spawns exactly that — an ACP client for ACP mode, the
CLI in its own terminal. That process builds the agent's environment (§5),
reads secret values from bento's home, supplies a `Stdin` agent's one-shot
prompt on its standard input, and replaces itself with the installed agent's
bin. So no caller builds or parses a command line, secret values never pass
through a caller, and once the agent starts bento is gone: stdio and signals
are the agent's.

## 10. The protocol — `serve/`, `contract/protocol.rs`

JSON-RPC 2.0, one message per line, over the stdio of `bento serve` — ACP's
framing. `bento serve` is the one fixed entry point a program needs.

| method | does |
|---|---|
| `initialize { protocolVersion }` | agrees on the version; returns bento's version and the agents |
| `agents/list` | each agent, with each of its packages' pinned and installed version |
| `agents/install { agent }` | installs the pinned version of each of the agent's packages (§7) |
| `boxes/list`, `boxes/get { name }` | the boxes; one box's spec, whether it is applied, and its last apply's `ApplyReport` |
| `boxes/apply { name, spec }` | validates, stores, translates for all five agents; creates the box if absent; returns an `ApplyReport` |
| `boxes/delete { name }` | deletes the box, sign-ins included |
| `secrets/set { name, value }`, `secrets/delete { name }` | writes or removes a secret; removing an unset name succeeds |
| `secrets/list` | names only — no method returns a value |
| `launch/prepare { box, agent, mode, workspace }` | a `Launch` (§9) |

```text
AgentStatus  { agent, packages : [PackageStatus] }
PackageStatus { name, pinned, installed : Option Text }
InstalledPackage { name, version }
ApplyReport  { failures : [TranslateFailure] }        -- empty = clean
TranslateFailure { agent, detail : Text }

Error = NotInstalled Agent | NoSuchBox BoxName | NotApplied BoxName
      | MissingSecret EnvName | NoSuchWorkspace AbsPath | InvalidSpec [SpecFault]
      | TranslateFailed [TranslateFailure] | InstallFailed Agent Text
      | UnsupportedVersion { requested, supported : Nat } | Busy | Io Text
```

- **Errors are typed**: a JSON-RPC error's `data` is one `Error` variant; a
  client matches on the variant.
- **A launch uses only an applied box.** A box records the digest of the last
  spec that translated cleanly for every agent; `launch/prepare` returns
  `NotApplied` while the stored spec differs from it.
- **Apply translates all five agents together**, so no agent is left on an
  older spec. Per-agent failures are data in an `ApplyReport`, not an
  `Error`; `TranslateFailed` carries the same list for a method that must
  fail when a translation it depends on did not succeed.
- **Mutating requests take an exclusive lock on bento's home**; a second one
  fails with `Busy` rather than waiting, and reads do not lock. Any other
  failure to read or write bento's home is `Io`.
- **`initialize` rejects an unsupported version** with `UnsupportedVersion`,
  naming the one bento supports.
- **Framing and codes.** A request with no `params` has empty params; a
  `params` that is not an object is invalid (-32602) and rejected before
  dispatch, writing nothing. A line that is not JSON is -32700; a message
  that is not a request is -32600; an unknown method, or one not yet served
  (§11), is -32601. A bento `Error` is -32000, with the variant as the
  error's `data`. A message without an `id` is a notification; bento defines
  none and ignores it. Invalid `secrets/set` params are reported without
  quoting what was sent (I4).
- **The schema is generated from the Rust types** and checked in at
  `bento/schema/protocol.json` (G5). A breaking change bumps
  `protocolVersion`.

**The CLI calls the core in-process**, one subcommand per method except
`initialize`, which is protocol-only: a handshake has no meaning outside a
session. `bento run`, `bento exec` and `bento acp` are shortcuts: `prepare`,
then spawn the `Launch` in the terminal. Nothing the CLI does is out of the
protocol's reach. `bento secrets set NAME` reads the value from standard
input, so it never appears in a command line.

## 11. Deferred and open assumptions

**Built:** `contract/`, `agents/`, `store/`, `install/` and `serve/`;
`initialize`, `agents/*` and `secrets/*` are served, and `agents/*` and
`secrets/*` have CLI subcommands.

**Deferred:**

- **The Translator** (`boxes/`) — translating a spec into each agent's files (§8).
- **The Runner** (`launch/`), including the private launch entry (§9). Only
  the pure `Launch` value and the environment builder exist.
- **The applied-spec digest** (`NotApplied`, §10).
- **`boxes/*` and `launch/prepare`** — the methods and their CLI
  subcommands, with `bento run`, `bento exec` and `bento acp`; each answers
  -32601 until it exists.
- **Other targets** — writing a spec into the operator's own agent setup
  (`User`) or into a project folder (`Project`). Only the private box exists.
- **Cross-agent session handoff** — continuing one session in another agent.
- **Live tool toggles** — switching MCP servers mid-session through a gateway.
- **Confinement** — limiting what an agent's tools can read or write.
- **Pinned runtimes** — Node, from the distribution package.
- **Secrets** — the OS keychain, per-box secrets, and scoping each secret to
  the MCP server that names it.
- **Install progress**, and **agents beyond the five**.
- **More in the spec** — subagents, commands, hooks, model choice,
  permissions.

**Known gaps** (none breaks a contract above):

- `bento secrets set` gives no terminal prompt; the value is read from
  standard input only.
- Some Installer I/O errors do not name the path they failed on.
- `serve` sets no limit on a single line's length, so a client can exhaust
  memory.
- `tools/` and its subdirectories take their modes from the umask; only the
  root is 0700.
- `Spec::check` takes the names no secret may take as a `Reserved` value; no
  non-test caller exists yet, so the apply path in `boxes/` must pass
  `registry::reserved()`, pinned by an apply test when it is built.

**Open assumptions** — each unverified until its guard runs:

| | assumption | checked by |
|---|---|---|
| A2 | Each agent reads MCP, skills and instructions from its redirected root, including Codex's legacy `$CODEX_HOME/skills` | G2 |
| A3 | Reads straight from `~` are the known leaks I2 accepts: opencode reads `~/.claude/CLAUDE.md`, `~/.claude/skills` and `~/.agents/skills`; others may read `~/.agents/skills`. G2 lists them exactly | G2 |
| A4 | Each entry's `scrub` list and `scrub_prefixes` cover every credential variable its agent reads; they are also the names a spec's secret is refused under (`AgentVariable`), so a gap lets such a secret through | G3 (live only — the pure part checks that the listed names and prefixes are removed, not that the list is complete) |
| A5 | Inside opencode, XDG-based tools other than mise tolerate the box's XDG folders | none yet |
| A6 | Claude's and Codex's ACP adapters behave like their CLIs, though each embeds its own agent version | G7 |
| A7 | Each ACP entry honours the same root variables as its CLI | G2 |
| A8 | Signing in to Claude with a personal subscription inside bento is within Anthropic's terms for personal and tester use; checked before bento reaches anyone else ([`reference/claude-code.md`](reference/claude-code.md)) | a terms check |
| A9 | Gemini CLI's `.env` search falls back to `~/.env` in the real `HOME` (not `GEMINI_CLI_HOME`) when no project `.env` is found, so an operator-home `.env` can still reach Gemini regardless of I2's scrub ([`reference/gemini-cli.md`](reference/gemini-cli.md)) | G3 (live only) |
| A11 | Each validated name's published schema pattern (`BoxName`, `EnvName`, `ServerName`, `HttpUrl`, `AbsPath`) accepts exactly what its `parse` accepts; the two are kept equivalent by hand | none yet (a mechanical check needs a regex engine, which is not a dependency) |
| A12 | Each agent accepts its one-shot form: Gemini and Copilot take `--prompt=value`; Claude (`claude -p`) and Codex (`codex exec`) take the prompt on standard input only, with no positional argument | G7 |
| A13 | A secret may take a process-wide variable name that changes every agent's runtime (`HOME`, `PATH`, `LD_PRELOAD`, `NODE_OPTIONS`, `HTTPS_PROXY`, `NODE_EXTRA_CA_CERTS`, …); none is refused yet | none yet (whether to refuse them is undecided) |

## 12. Guards

| guard | asserts | exists today | deferred |
|---|---|---|---|
| G1 | for every agent and mode, a synthetic operator home is never written | — | all of it: locally, needs installed agents and `strace` |
| G2 | for every agent, the box's MCP servers, skills and instructions are visible, and no redirected operator location is opened | — | all of it: locally |
| G3 | no listed `scrub` name or `scrub_prefixes` prefix reaches the agent, in any mode; that the lists are complete (A4, A9) is checked live only | the pure part: the environment builder, in CI | the live part: locally, needs installed agents |
| G4 | a sentinel secret value appears nowhere in a translated box | — | all of it, in CI, with the Translator |
| G5 | the checked-in protocol schema equals the generated one | all of it, in CI | — |
| G6 | every pinned package installs with its digests checked, and a tampered integrity or sha256 is refused | all of it, locally: `cargo test --test g6_install -- --ignored` | — |
| G7 | across modes on one box, the same configuration is visible, and one-shot runs | — | all of it: locally |
| G8 | apply, plant a marker in each agent's state, apply again: every marker is unchanged | — | all of it, in CI, with the Translator |
| G9 | `contract/` and `agents/` contain none of the forms an accidental I/O call takes: `fs::`, `process::`, `net::`, `std::env::`, `env::var`, `io::stdin`/`stdout`/`stderr`, `print!`/`println!`/`dbg!`, `ureq`, `File::`, `Command::`, the `Path` filesystem methods (`.exists(`, `.is_file(`, `.read_dir(`, `.metadata(`, …), or a `use std…;` naming `fs`, `process`, `net`, `env`, `stdin`, `stdout` or `stderr` (a text match: a deliberate alias passes it) | all of it, in CI | — |
| G10 | each folder imports only folders to its left in `contract ← agents ← store ← install ← serve`, outside `#[cfg(test)]` (a text match on `crate::<folder>`) | all of it, in CI | — |

A local guard is `#[ignore]`d in CI; run with `--ignored`, a missing agent,
`strace` or network fails it with the reason, so a skip is never reported as
a pass.

**Properties pinned by unit tests, in CI:**

| property | § | test |
|---|---|---|
| each entry's roots and scrub lists are valid and disjoint | §5 | `registry::tests::roots_and_scrub_are_valid_and_disjoint` |
| each command names a package of its entry | §5 | `registry::tests::every_command_names_a_package_of_its_entry` |
| no exact scrub name is already covered by a prefix | §5 | `registry::tests::scrub_prefixes_are_valid_and_not_redundant_with_exact_names` |
| Claude and Codex take the one-shot prompt on stdin | §5 | `registry::tests::claude_and_codex_take_the_oneshot_prompt_on_stdin` |
| every npm lock pins its package and digests every dependency | §5, §7 | `registry::tests::every_npm_lock_pins_its_package_and_digests_every_dependency` |
| `reserved` is every agent's roots, scrub names and prefixes | §4 | `registry::tests::reserved_is_every_agents_roots_and_scrub_lists`, `registry::tests::root_vars_is_every_agents_root_variables` |
| each command's bin is provided by its package on every platform | §5 | `registry::tests::every_bin_is_provided_by_its_package_on_every_platform` |
| the one-shot prompt never appears where it could be read as a flag | §5 | `registry::tests::oneshot_prompt_never_appears_unsafely` |
| every digest has its format | §5 | `registry::tests::digests_have_their_format` |
| install folder names are unique | §5, §6 | `registry::tests::package_dir_names_are_unique` |
| opencode is redirected through every XDG root | §5 | `registry::tests::opencode_is_redirected_through_every_xdg_root` |
| each agent's roots match the §8 table | §8 | `registry::tests::each_agents_roots_match_designs_table` |
| a secret named like any agent's root variable is rejected | §4 | `spec::tests::secret_named_like_any_agents_root_variable_is_rejected` |
| a secret named like any agent's own variable is rejected, in env and headers; a root variable is only `ReservedSecret` | §4 | `spec::tests::secret_named_like_an_agents_own_variable_is_rejected`, `spec::tests::a_secret_header_named_like_an_agents_variable_is_rejected`, `spec::tests::a_root_variable_under_an_agent_prefix_is_one_reserved_fault` |
| a `BoxName` can be neither a path nor a flag | §6 | `names::tests::box_name_rejects_path_like_values`, `names::tests::box_name_rejects_a_leading_dash` |
| a non-UTF-8 home is an `Io` error and creates nothing | §6 | `home::tests::a_non_utf8_bento_home_or_home_is_an_io_error_and_creates_nothing` |
| the home is owner-only, even when it already existed | §6 | `home::tests::ensure_makes_a_pre_existing_root_owner_only`, `home::tests::ensure_creates_an_owner_only_root_with_an_empty_npmrc` |
| the secrets file stays owner-only | §6 | `secrets::tests::secrets_file_is_owner_only` |
| a write is atomic and leaves no temp file | §6 | `fsx::tests::write_atomic_replaces_the_file_with_the_mode_and_leaves_no_temp_file` |
| npm's environment drops every operator npm setting | §7 | `install::tests::npm_env_drops_every_operator_npm_setting` |
| a missing platform package fails the install | §7 | `install::tests::verify_npm_tree_refuses_a_missing_platform_package` |
| a digest mismatch unpacks nothing | §7 | `install::tests::unpack_binary_refuses_a_digest_mismatch_and_writes_nothing` |
| a download has connect and global timeouts | §7 | `install::tests::download_agent_has_a_connect_and_global_timeout` |
| a failed install leaves nothing installed | §7 | `install::tests::a_failed_install_leaves_nothing_installed` |
| a second lock holder is `Busy` | §10 | `lock::tests::a_second_holder_is_busy_until_the_first_drops`; `tests/serve.rs` `a_mutation_while_the_home_is_locked_is_busy` |
| a lock carries its home; a write lands in the lock's home | §6 | `lock::tests::the_lock_carries_the_home_it_was_taken_on`, `secrets::tests::a_write_lands_in_the_locks_home` |
| non-object params are invalid and write nothing | §10 | `tests/serve.rs` `missing_params_are_an_empty_object_and_any_other_non_object_is_invalid`, `array_params_are_invalid_and_write_nothing` |
| invalid `secrets/set` params never echo the value | §10 | `tests/serve.rs` `invalid_secrets_set_params_never_echo_the_value` |
