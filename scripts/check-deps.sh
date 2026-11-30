#!/usr/bin/env bash
# G-deps: srava and bento meet only over ACP, so neither side's Cargo
# workspace resolves a local package from outside its own folder, nor a
# package from this repository by git.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
status=0

check() {
  local side="$1" hits
  hits="$(cargo metadata --format-version 1 --manifest-path "$root/$side/Cargo.toml" \
    | jq -r --arg own "$root/$side/" '
        .packages[]
        | select((.source == null and (.manifest_path | startswith($own) | not))
                 or ((.source // "") | test("professor-flux/(srava|bento)"; "i")))
        | "  \(.name) \(.manifest_path)"')"
  if [[ -n "$hits" ]]; then
    echo "G-deps: $side resolves packages from outside $side/:" >&2
    echo "$hits" >&2
    status=1
  fi
}

check srava
check bento
exit "$status"
