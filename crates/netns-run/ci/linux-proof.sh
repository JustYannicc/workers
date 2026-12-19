#!/bin/bash
# The crate's Linux proof, for a disposable Linux host (a CI runner), run as an ordinary user:
#
# 1. Each fix's test, run against the crate as it was before that fix, must FAIL, having reached
#    the check that decides it (`netns-run-check: <what>`), with the exact failure that shows the
#    hole (a pattern per test), and without passing: a test that passes on the old crate too,
#    stops before its check, or fails for any other reason fails the proof. The first fixes are
#    shown against OLD_REV, the crate before them; the later ones against REVIEW_REV, the crate
#    they were found in.
# 2. Then `$NETNS_RUN_FALLBACK_SETUP` runs, when set (the workflow loads the tunnel modules, so
#    every new network namespace holds fallback devices, down and bare). The demonstrations that
#    need them run after it; the others before, since REVIEW_REV refuses such a namespace.
# 3. Every test of the crate, the namespace tests required to run (NETNS_RUN_REQUIRE=1), and
#    every Linux integration test must print `netns-run-passed: <name>`: one that returned early
#    or never ran fails the proof.
#
# Usage: crates/netns-run/ci/linux-proof.sh [OLD_REV [REVIEW_REV]]   (from the repository's root)
set -uo pipefail

old_rev=${1:-6c5089bb5}
review_rev=${2:-a6050c508}
crate=crates/netns-run
logs=${LOGS:-$(mktemp -d)}
export NETNS_RUN_REQUIRE=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
failed=0
bad() {
  echo "FAIL $*"
  failed=1
}

# The crate at REV with this commit's tests, in a folder of its own. Not under /tmp, which the
# namespace masks: the old crate must run from where it is.
old_tree() {
  local rev=$1 dir
  dir=$(mktemp -d -p "${RUNNER_TEMP:-$HOME}")
  git archive "$rev" "$crate" | tar -x -C "$dir"
  rm -rf "$dir/$crate/tests"
  cp -R "$crate/tests" "$dir/$crate/tests"
  echo "$dir"
}
old=$(old_tree "$old_rev")
# The dynamic forwards' tests use API the crate before the fixes does not have.
rm -f "$old/$crate/tests/dynamic.rs"
review=$(old_tree "$review_rev")

# where | test file | test name | the check it must reach | what its failure must say (ERE)
# `where` is `old` or `review`, and `-after` for one that runs after the fallback setup.
demos=(
  'old|linux|the_child_cannot_push_keystrokes_into_the_callers_terminal|tiocsti|tiocsti => pushed'
  'old|linux|a_root_caller_is_refused_and_runs_nothing|as-root|the child ran'
  'old|linux|a_capable_caller_is_refused_and_runs_nothing|capable|the child ran'
  'old|linux|an_unshare_on_path_is_never_used|planted-unshare|the `unshare` on PATH ran'
  'old|linux|only_unix_inet_and_netlink_sockets_can_be_made_in_both_profiles|families|right: "EAFNOSUPPORT"'
  'old|linux|the_hosts_terminals_are_not_there_inside|devpts|right: "ptmx"'
  'old|linux|the_cgroup_tree_cannot_be_read_or_written_inside|cgroup|entries => [1-9]'
  'old|linux|a_burst_of_connections_through_a_descriptor_forward_all_arrive|burst|right: "200"'
  'old|cli|a_port_forwarded_twice_or_too_many_forwards_is_a_usage_error|usage-exit|right: Some\(64\)'
  'review|dynamic|a_dynamic_add_of_a_port_below_1024_is_listened_on|low-port|left: Err\(SetupFailed\)'
  'review|dynamic|an_answer_that_never_comes_closes_the_pair_instead_of_wedging_it|lost-answer|the control path is wedged'
  'review|linux|a_setup_step_after_the_go_is_a_setup_failure_in_both_profiles|after-go-default|came back as the child.s status \(Some\(126\)\)'
  'review|linux|a_mask_named_through_a_symlink_is_refused_and_runs_nothing|mask-link|the child ran'
  'review-after|linux|fallback_tunnel_devices_down_without_addresses_do_not_stop_the_namespace|fallback-devices|not only lo'
)

# Runs the demonstrations whose `where` is $1 or $2.
demonstrate() {
  local demo where binary name check want tree rev log code
  for demo in "${demos[@]}"; do
    IFS='|' read -r where binary name check want <<<"$demo"
    [ "$where" = "$1" ] || [ "$where" = "$2" ] || continue
    case "$where" in
      old) tree=$old rev=$old_rev ;;
      *) tree=$review rev=$review_rev ;;
    esac
    log="$logs/old-$name.log"
    (cd "$tree/$crate" && cargo test --locked --test "$binary" -- --exact "$name" --nocapture) >"$log" 2>&1
    code=$?
    if [ $code = 0 ]; then
      bad "$name passes on $rev too: it shows nothing"
    elif ! grep -q "^test $name" "$log"; then
      bad "$name did not run against $rev (log: $log)"
    elif ! grep -qx "netns-run-check: $check" "$log"; then
      bad "$name failed on $rev before its check ($check): $(grep -m1 -A3 'panicked at' "$log")"
    elif grep -qx "netns-run-passed: $name" "$log"; then
      bad "$name says it passed on $rev"
    elif ! grep -qE -- "$want" "$log"; then
      bad "$name failed on $rev, but not as the hole shows ($want): $(grep -m1 -A4 'panicked at' "$log")"
    else
      echo "ok   $name fails on $rev at $check: $(grep -m1 -oE -- "$want.{0,80}" "$log")"
    fi
  done
}

echo "== each fix's test fails on the crate before it, at its check"
demonstrate old review

if [ -n "${NETNS_RUN_FALLBACK_SETUP:-}" ]; then
  echo "== fallback setup: $NETNS_RUN_FALLBACK_SETUP"
  bash -c "$NETNS_RUN_FALLBACK_SETUP" || bad "the fallback setup failed"
  unshare --user --map-root-user --net cat /proc/net/dev | tail -n +3 | cut -d: -f1 | tr -d ' ' | tr '\n' ' '
  echo
fi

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

if [ -n "${NETNS_RUN_FALLBACK_SETUP:-}" ]; then
  echo "== the fixes that need the fallback devices fail on the crate before them"
  demonstrate review-after review-after
fi

[ $failed = 0 ] && echo "PASS" || echo "FAILED"
exit $failed
