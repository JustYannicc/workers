#!/bin/bash
# policy.sh: every test iii's CI runs because of iii-permissions.yaml, and nothing else: fp (all), approval-gate's repository_permissions,
# workflow (all), opengantry (a Node worker). Run it in a checkout of iii-hq/workers with Node 22 and Rust, after nothing else: it builds the pages itself.
# approval-gate's other tests start a real engine with the state worker and don't read the file.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)" || exit 1
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 III_TELEMETRY_ENABLED=false
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -f "$here/pages.sh" ] || curl -fsSL --retry 6 --retry-all-errors -o "$here/pages.sh" https://raw.githubusercontent.com/JustYannicc/workers/proof-tools/pages.sh || exit 1
bash "$here/pages.sh" fp approval-gate workflow || exit 1
export SKIP_UI_BUILD=1
red=""
part() { echo "::group::$1"; shift; "$@"; local s=$?; echo "::endgroup::"; return $s; }
part "fp" cargo test --locked --all-features --no-fail-fast --manifest-path fp/Cargo.toml || red="$red fp"
part "approval-gate" cargo test --locked --all-features --manifest-path approval-gate/Cargo.toml --test repository_permissions || red="$red approval-gate"
part "workflow" cargo test --locked --all-features --no-fail-fast --manifest-path workflow/Cargo.toml || red="$red workflow"
node_worker() { (cd opengantry && pnpm install --frozen-lockfile --ignore-scripts > /tmp/opengantry-install.log 2>&1 || { tail -20 /tmp/opengantry-install.log; exit 1; }; node --test); }
part "opengantry" node_worker || red="$red opengantry"
[ -z "$red" ] || { echo "::error::policy.sh: red:$red"; exit 1; }
echo "policy.sh: fp, approval-gate, workflow and opengantry agree with iii-permissions.yaml"
