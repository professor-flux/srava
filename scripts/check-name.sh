#!/usr/bin/env bash
# G-name: bento serves any ACP client, so no tracked file under bento/ names
# srava, in its path or its contents.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

hits="$(
  git ls-files bento/ | grep -i srava || true
  git ls-files -z bento/ | xargs -0 grep -il srava -- || true
)"

if [[ -n "$hits" ]]; then
  echo "G-name: files under bento/ name srava:" >&2
  echo "$hits" | sort -u | sed 's/^/  /' >&2
  exit 1
fi
