#!/usr/bin/env bash
set -euo pipefail

# Builds the workers of the stack and runs the tests against them.
#   ./run-tests.sh             build, then test
#   ./run-tests.sh --no-build  test what the last run built

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
workers=(queue state iii-directory session-manager context-manager cron harness acp-client)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$repo/target/acp-client-e2e"}
engine=${III_BIN:-$(command -v iii || true)}
[ -x "$engine" ] || { echo "no iii engine: put it on PATH or name it in III_BIN" >&2; exit 2; }

if [ "${1:-}" != --no-build ]; then
  for worker in "${workers[@]}"; do
    cargo build --locked --manifest-path "$repo/$worker/Cargo.toml" --bin "$worker"
  done
fi

bin="$CARGO_TARGET_DIR/acp-client-e2e-bin"
mkdir -p "$bin"
for worker in "${workers[@]}"; do ln -sf "$CARGO_TARGET_DIR/debug/$worker" "$bin/$worker"; done
ln -sf "$engine" "$bin/iii"

cd "$here"
[ -d node_modules ] || npm ci --no-audit --no-fund
E2E_BIN="$bin" npm test
# Builds the real workers and runs /clear across a real engine with a scripted
# agent. Needs cargo, pnpm (the workers embed their pages) and an iii engine:
# III_ENGINE_BIN, or iii on the PATH. No agent CLI and no sign-in.
set -euo pipefail

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)"
III_ENGINE_BIN="${III_ENGINE_BIN:-$(command -v iii || true)}"
if [[ "$III_ENGINE_BIN" != /* || ! -x "$III_ENGINE_BIN" ]]; then
  echo 'Set III_ENGINE_BIN to the absolute path of an iii engine' >&2
  exit 1
fi

# One target directory builds what the workers share once.
export CARGO_TARGET_DIR="$repo/target/acp-client-e2e"
bin="$CARGO_TARGET_DIR/debug"
export III_ENGINE_BIN
export III_STATE_BIN="$bin/state"
export QUEUE_BIN="$bin/queue"
export SESSION_MANAGER_BIN="$bin/session-manager"
export HARNESS_BIN="$bin/harness"
# The workers must not find a person's own project.
unset III_URL III_NAMESPACE III_CONFIG_NAME

for worker in state queue session-manager harness; do
  cargo build --locked --manifest-path "$repo/$worker/Cargo.toml" --bin "$worker"
done
cargo test --locked --manifest-path "$repo/acp-client/Cargo.toml" --features test-fixtures \
  --test e2e -- --ignored --nocapture
