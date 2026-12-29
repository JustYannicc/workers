#!/bin/bash
# pages.sh WORKER...: builds the pages a Rust worker compiles in, for itself and for every worker it depends on by path (dev-dependencies too).
# Without them `SKIP_UI_BUILD=1 cargo ...` stops in crates/console-ui/src/ui_build.rs. Run it in a checkout of iii-hq/workers, before cargo.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
command -v pnpm > /dev/null || npm install -g pnpm@11.13.1 > /dev/null
[ -d node_modules ] || pnpm install --frozen-lockfile --ignore-scripts > /tmp/pages-install.log 2>&1 || { tail -20 /tmp/pages-install.log; exit 1; }
seen=" "
need() { # a worker, then what its Cargo.toml files name as ../OTHER
  case "$seen" in *" $1 "*) return 0 ;; esac
  [ -f "$1/Cargo.toml" ] || return 0
  seen="$seen$1 "
  local d
  for d in $(git ls-files "$1/Cargo.toml" "$1/**/Cargo.toml" | xargs cat | grep -oE 'path *= *"(\.\./)+[a-z][a-z0-9-]*"' | sed -E 's/.*\///; s/"//'); do need "$d"; done
}
for w in "$@"; do need "$w"; done
n=0
for w in $seen; do for p in ui native-ui web cursor; do
  [ -f "$w/$p/package.json" ] && grep -q '"build"' "$w/$p/package.json" || continue
  pnpm --dir "$w/$p" build > /tmp/pages-build.log 2>&1 || { echo "pages.sh: $w/$p does not build"; tail -30 /tmp/pages-build.log; exit 1; }
  [ -n "$(ls -A "$w/$p/dist" 2> /dev/null)" ] || { echo "pages.sh: $w/$p/dist is empty after its build"; exit 1; }
  n=$((n + 1))
done; done
echo "pages.sh: $n pages built for:$seen"
