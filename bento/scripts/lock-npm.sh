#!/usr/bin/env bash
# Writes the lockfile bento installs NAME@VERSION from (design §5, §7):
#
#   scripts/lock-npm.sh @scope/name 1.2.3
#
# Run it whenever a registry pin moves. Resolution happens in a throwaway
# folder with its own npm cache and an empty npm config, so neither the
# operator's npm setup nor their home is read or written.
set -euo pipefail

name="$1"
version="$2"
bento="$(cd "$(dirname "$0")/.." && pwd)"
slug="${name#@}"
slug="${slug//\//-}"
out="$bento/registry/npm/$slug@$version.lock.json"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
: >"$tmp/npmrc"
: >"$tmp/npmrc-global"
for var in $(env | cut -d= -f1 | grep -i '^npm_config_' || true); do
  unset "$var"
done
export HOME="$tmp/home" \
  npm_config_cache="$tmp/cache" \
  npm_config_userconfig="$tmp/npmrc" \
  npm_config_globalconfig="$tmp/npmrc-global" \
  npm_config_registry="https://registry.npmjs.org/" \
  npm_config_update_notifier=false
mkdir -p "$HOME" "$(dirname "$out")"

cd "$tmp"
node -e 'const [n, v] = process.argv.slice(1);
  process.stdout.write(JSON.stringify({name: "bento-pin", private: true, dependencies: {[n]: v}}))' \
  "$name" "$version" >package.json
npm install --package-lock-only --ignore-scripts --no-audit --no-fund >/dev/null
cp package-lock.json "$out"
echo "$out"
