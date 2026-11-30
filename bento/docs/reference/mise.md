# mise — reference

Facts about mise's own directory variables that bento's design relies on
(§5: pinning them before opencode's run redirects the XDG folders into the
box). Source: `mise.jdx.dev/directories.html`, read 2026-09-30. Re-verify on
every mise version bump.

## Directory variables

| variable | Linux default | macOS default |
|---|---|---|
| `MISE_CONFIG_DIR` | `${XDG_CONFIG_HOME:-$HOME/.config}/mise` | `${XDG_CONFIG_HOME:-$HOME/.config}/mise` |
| `MISE_DATA_DIR` | `${XDG_DATA_HOME:-$HOME/.local/share}/mise` | `${XDG_DATA_HOME:-$HOME/.local/share}/mise` |
| `MISE_STATE_DIR` | `${XDG_STATE_HOME:-$HOME/.local/state}/mise` | `${XDG_STATE_HOME:-$HOME/.local/state}/mise` |
| `MISE_CACHE_DIR` | `${XDG_CACHE_HOME:-$HOME/.cache}/mise` | `~/Library/Caches/mise` |

- **`MISE_CACHE_DIR` is the one variable that does not follow `XDG_CACHE_HOME`
  on macOS**: its default is `~/Library/Caches/mise` regardless of what
  `XDG_CACHE_HOME` is set to. The other three follow their XDG variable on
  both platforms.

## Not yet verified

- `MISE_INSTALLS_DIR`, `MISE_SHIMS_DIR`, `MISE_SYSTEM_INSTALLS_DIR` and
  `MISE_SYSTEM_SHIMS_DIR` exist but bento does not pin them — no agent bento
  runs is known to read them directly.
