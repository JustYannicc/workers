#!/bin/bash
# The crate's Linux proof, for a disposable Linux host (a CI runner), run as an ordinary user:
#
# 1. Every test of the crate, the namespace tests required to run (NETNS_RUN_REQUIRE=1), and
#    every Linux integration test must print `netns-run-passed: <name>`: one that returned early
#    or never ran fails the proof.
# 2. Each security fix's test, run against the crate as it was before the fixes (OLD_REV), must
#    FAIL, having reached the check that decides it (`netns-run-check: <what>`), with the exact
#    failure that shows the hole (a pattern per test), and without passing: a test that passes on
#    the old crate too, stops before its check, or fails for any other reason fails the proof.
#
# Usage: crates/netns-run/ci/linux-proof.sh [OLD_REV]   (from the repository's root)
set -uo pipefail

old_rev=${1:-6c5089bb5}
crate=crates/netns-run
logs=${LOGS:-$(mktemp -d)}
export NETNS_RUN_REQUIRE=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
failed=0
bad() {
  echo "FAIL $*"
  failed=1
}

echo "== the crate's tests, at $(git rev-parse --short HEAD)"
(cd "$crate" && cargo test --locked --no-fail-fast -- --nocapture) >"$logs/new.log" 2>&1
code=$?
grep -E '^test |^test result|^netns-run-' "$logs/new.log"
[ $code = 0 ] || bad "cargo test exited $code (log: $logs/new.log)"

echo "== every Linux integration test reached its end"
for binary in linux dynamic cli; do
  names=$(cd "$crate" && cargo test --locked --test "$binary" -- --list --format=terse 2>/dev/null | sed -n 's/: test$//p')
  [ -n "$names" ] || bad "no tests listed in tests/$binary.rs"
  for name in $names; do
    if grep -qx "netns-run-passed: $name" "$logs/new.log"; then
      echo "ok   $binary::$name"
    else
      bad "$binary::$name printed no netns-run-passed marker"
    fi
  done
done

echo "== each fix's test fails on the crate before the fixes ($old_rev), at its check"
# Not under /tmp, which the namespace masks: the old crate must run from where it is.
old=$(mktemp -d -p "${RUNNER_TEMP:-$HOME}")
git archive "$old_rev" "$crate" | tar -x -C "$old"
rm -rf "$old/$crate/tests"
cp -R "$crate/tests" "$old/$crate/tests"
# The dynamic forwards' tests use API the old crate does not have.
rm -f "$old/$crate/tests/dynamic.rs"
# test file | test name | the check it must reach | what its failure must say (extended regex)
demos=(
  'linux|the_child_cannot_push_keystrokes_into_the_callers_terminal|tiocsti|tiocsti => pushed'
  'linux|a_root_caller_is_refused_and_runs_nothing|as-root|assertion failed: !output.status.success\(\)'
  'linux|a_capable_caller_is_refused_and_runs_nothing|capable|assertion failed: !output.status.success\(\)'
  'linux|an_unshare_on_path_is_never_used|planted-unshare|the `unshare` on PATH ran'
  'linux|only_unix_inet_and_netlink_sockets_can_be_made_in_both_profiles|families|right: "EAFNOSUPPORT"'
  'linux|the_hosts_terminals_are_not_there_inside|devpts|right: "ptmx"'
  'linux|the_cgroup_tree_cannot_be_read_or_written_inside|cgroup|entries => [1-9]'
  'linux|a_burst_of_connections_through_a_descriptor_forward_all_arrive|burst|right: "200"'
  'cli|a_port_forwarded_twice_or_too_many_forwards_is_a_usage_error|usage-exit|right: Some\(64\)'
)
for demo in "${demos[@]}"; do
  IFS='|' read -r binary name check want <<<"$demo"
  log="$logs/old-$name.log"
  (cd "$old/$crate" && cargo test --test "$binary" -- --exact "$name" --nocapture) >"$log" 2>&1
  code=$?
  if [ $code = 0 ]; then
    bad "$name passes on $old_rev too: it shows nothing"
  elif ! grep -q "^test $name" "$log"; then
    bad "$name did not run against $old_rev (log: $log)"
  elif ! grep -qx "netns-run-check: $check" "$log"; then
    bad "$name failed on $old_rev before its check ($check): $(grep -m1 -A3 'panicked at' "$log")"
  elif grep -qx "netns-run-passed: $name" "$log"; then
    bad "$name says it passed on $old_rev"
  elif ! grep -qE -- "$want" "$log"; then
    bad "$name failed on $old_rev, but not as the hole shows ($want): $(grep -m1 -A4 'panicked at' "$log")"
  else
    echo "ok   $name fails on $old_rev at $check: $(grep -m1 -oE -- "$want.{0,80}" "$log")"
  fi
done

[ $failed = 0 ] && echo "PASS" || echo "FAILED"
exit $failed
