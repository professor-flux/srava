#!/usr/bin/env bash
# G-baseline: the root AGENTS.md vendors ~/Work/config/AGENTS.md verbatim,
# from "## Scope and Precedence" to the end of the source. Local only: CI
# cannot see ~/Work/config.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
source="${1:-$HOME/Work/config/AGENTS.md}"

if [[ ! -f "$source" ]]; then
  echo "G-baseline: no source at $source" >&2
  exit 2
fi

expected="$(sed -n '/^## Scope and Precedence$/,$p' "$source"; printf '\n---\n')"
actual="$(awk '/^## Scope and Precedence$/{on=1} /^## Project-Local$/{exit} on' \
  "$root/AGENTS.md")"

if ! diff <(printf '%s\n' "$expected") <(printf '%s\n' "$actual"); then
  echo "G-baseline: $root/AGENTS.md drifted from $source" >&2
  exit 1
fi
