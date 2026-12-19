#!/bin/bash
# The Linux proof of the netns-run crate and of the tailscale launcher built on it, for a
# disposable Linux host (a CI runner), run as an ordinary user:
#
# 1. Each fix's test, run against the code of the commit before that fix (the demo's base), must
#    FAIL, having reached the check that decides it (`netns-run-check: <what>`), with the exact
#    failure that shows the hole (a pattern per test), and without passing: a test that passes on
#    its base too, stops before its check, or fails for any other reason fails the proof. The
#    base's tree gets this commit's tests: `tests/`, and for a test of the crate's own modules
#    (`lib`), the `src/<module>_proof.rs` file it lives in, added to that module as `proof`.
# 2. Then `$NETNS_RUN_FALLBACK_SETUP` runs, when set (the workflow loads the tunnel modules, so
#    every new network namespace holds fallback devices, down and bare). The demonstrations that
#    need them (phase `tunnels`) run after it; the others (phase `plain`) before, since an older
#    base refuses such a namespace.
# 3. Every test of the crate, the namespace tests required to run (NETNS_RUN_REQUIRE=1), every
#    Linux integration test, and every demonstrated test must print `netns-run-passed: <name>`
#    on this commit: one that returned early or never ran fails the proof.
#
# Usage: crates/netns-run/ci/linux-proof.sh   (from the repository's root)
set -uo pipefail

crate=crates/netns-run
logs=${LOGS:-$(mktemp -d)}
export NETNS_RUN_REQUIRE=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
# The tailscale crate embeds its console page at build time; these tests do not need it.
export SKIP_UI_BUILD=1
failed=0
bad() {
  echo "FAIL $*"
  failed=1
}

# A stand-in for the tailscale crate's built page, in the tailscale folder under $1.
page_stub() {
  if [ ! -f "$1/tailscale/ui/dist/page.js" ]; then
    mkdir -p "$1/tailscale/ui/dist"
    echo 'export {};' >"$1/tailscale/ui/dist/page.js"
    echo '[data-iii-ui="tailscale"]{}' >"$1/tailscale/ui/dist/styles.css"
  fi
}

# Sets `tree` to the code at BASE with this commit's tests, in a folder of its own made once, for
# CRATE (`netns-run`, or `tailscale` with the crates it builds on). Not under /tmp, which the
# namespace masks: the old code must run from where it is.
declare -A trees
tree=
tree_for() {
  local base=$1 which=$2 key="$1|$2" dir
  if [ -n "${trees[$key]:-}" ]; then
    tree=${trees[$key]}
    return
  fi
  dir=$(mktemp -d -p "${RUNNER_TEMP:-$HOME}")
  cp rust-toolchain.toml "$dir/"
  case "$which" in
    netns-run)
      git archive "$base" "$crate" | tar -x -C "$dir"
      rm -rf "$dir/$crate/tests"
      cp -R "$crate/tests" "$dir/$crate/tests"
      # The dynamic forwards' tests use API the crate before them does not have.
      [ "$base" = 6c5089bb5 ] && rm -f "$dir/$crate/tests/dynamic.rs"
      ;;
    tailscale)
      git archive "$base" tailscale crates | tar -x -C "$dir"
      rm -rf "$dir/tailscale/tests"
      cp -R tailscale/tests "$dir/tailscale/tests"
      page_stub "$dir"
      ;;
  esac
  trees[$key]=$dir
  tree=$dir
}

# Adds this commit's `src/<module>_proof.rs` to the base's module in TREE, as `proof`.
with_proof() {
  local tree=$1 module=$2 file="$1/$crate/src/$2.rs"
  [ -f "$file" ] || return 1
  cp "$crate/src/${module}_proof.rs" "$tree/$crate/src/"
  grep -q "^mod proof;" "$file" || printf '\n#[cfg(test)]\n#[path = "%s_proof.rs"]\nmod proof;\n' "$module" >>"$file"
}

# phase | base | crate | target | test name | the check it must reach | what its failure must say (ERE)
# `base` is the commit whose code the demo must fail on. `target` is a test file (`tests/<target>.rs`)
# or `lib`, for a test in `src/<module>_proof.rs` (its name `<module>::proof::<test>`).
demos=(
  'plain|6c5089bb5|netns-run|linux|the_child_cannot_push_keystrokes_into_the_callers_terminal|tiocsti|tiocsti => pushed'
  'plain|6c5089bb5|netns-run|linux|a_root_caller_is_refused_and_runs_nothing|as-root|the child ran'
  'plain|6c5089bb5|netns-run|linux|a_capable_caller_is_refused_and_runs_nothing|capable|the child ran'
  'plain|6c5089bb5|netns-run|linux|an_unshare_on_path_is_never_used|planted-unshare|the `unshare` on PATH ran'
  'plain|6c5089bb5|netns-run|linux|only_unix_inet_and_netlink_sockets_can_be_made_in_both_profiles|families|right: "EAFNOSUPPORT"'
  'plain|6c5089bb5|netns-run|linux|the_hosts_terminals_are_not_there_inside|devpts|right: "ptmx"'
  'plain|6c5089bb5|netns-run|linux|the_cgroup_tree_cannot_be_read_or_written_inside|cgroup|entries => [1-9]'
  'plain|6c5089bb5|netns-run|linux|a_burst_of_connections_through_a_descriptor_forward_all_arrive|burst|right: "200"'
  'plain|6c5089bb5|netns-run|cli|a_port_forwarded_twice_or_too_many_forwards_is_a_usage_error|usage-exit|right: Some\(64\)'
  'plain|a6050c508|netns-run|dynamic|a_dynamic_add_of_a_port_below_1024_is_listened_on|low-port|left: Err\(SetupFailed\)'
  'plain|a6050c508|netns-run|dynamic|an_answer_that_never_comes_closes_the_pair_instead_of_wedging_it|lost-answer|the control path is wedged'
  'plain|a6050c508|netns-run|linux|a_setup_step_after_the_go_is_a_setup_failure_in_both_profiles|after-go-default|came back as the child.s status \(Some\(126\)\)'
  'plain|a6050c508|netns-run|linux|a_mask_named_through_a_symlink_is_refused_and_runs_nothing|mask-link|the child ran'
  'tunnels|a6050c508|netns-run|linux|fallback_tunnel_devices_down_without_addresses_do_not_stop_the_namespace|fallback-devices|not only lo'
  'plain|426d6d5e5|netns-run|lib|links::proof::lo_is_the_loopback_device_by_its_flag_not_by_its_name_alone|lo-flag|without the loopback flag was taken for lo'
  'plain|426d6d5e5|netns-run|lib|links::proof::an_answer_to_no_request_of_the_helpers_is_refused|netlink-seq|sequence number 7 was taken as an answer'
  'plain|426d6d5e5|netns-run|lib|links::proof::an_answer_cut_short_by_the_helpers_buffer_is_refused_as_such|netlink-trunc|is not told apart: a record cut short'
  'plain|426d6d5e5|netns-run|lib|links::proof::a_helper_that_never_answers_is_killed_within_the_wait|helper-wait|still waits on a helper that never answers'
  'plain|426d6d5e5|netns-run|lib|inner::proof::a_binary_replaced_since_it_started_keeps_its_name|deleted-name|left: "tailscale \(dele"'
  'plain|426d6d5e5|tailscale|egress_run_in_place|an_unrouted_line_whose_assignment_cannot_be_followed_is_refused_unless_it_is_unroutable|unrouted-unfollowable|a held-back route: started'
  'plain|426d6d5e5|tailscale|egress_run_in_place|the_unrouted_wrap_names_the_file_the_routed_wraps_name|unrouted-wrap-file|the unrouted wrap names no file'
  'plain|426d6d5e5|tailscale|egress_run_in_place|an_unrouted_launcher_refuses_a_file_it_cannot_read_at_the_path_it_was_given|unrouted-explicit-file|damaged: started'
  'plain|426d6d5e5|tailscale|egress_run_in_place|a_routed_launcher_waits_out_a_file_from_before_the_state_folder_was_recorded|state-id-upgrade|refused at once instead of waiting'
  'plain|426d6d5e5|tailscale|egress_run_in_place|a_routed_launcher_whose_file_never_records_the_folder_it_finds_exits_75_and_says_why|state-id-mismatch|left: Some\(78\)'
  'plain|426d6d5e5|tailscale|egress_assignments|a_state_folder_recorded_as_another_restarts_every_routed_worker|state-id-restart|left: \[\]'
  'plain|9123331b1|tailscale|egress_assignments|an_unrouted_refusal_cleared_by_an_errors_kind_restarts_its_worker|refusal-kind-restart|left: \[\]'
  'plain|9123331b1|tailscale|egress_assignments|an_unrouted_refusal_of_an_unreadable_file_restarts_its_worker_once_it_is_rewritten|refusal-unreadable-restart|left: \[\]'
  'plain|9123331b1|tailscale|egress_assignments|an_unassigned_workers_launcher_refusal_is_listed|refusal-listed|refusal is not listed'
  'plain|9123331b1|tailscale|egress_run_in_place|a_file_with_an_error_kind_from_a_newer_worker_is_still_read|unknown-kind|is held up by a kind it does not know'
  'plain|9123331b1|tailscale|egress_run_in_place|a_file_that_vanishes_during_the_wait_reports_the_whole_wait|wait-reported|the time waited is not the whole wait'
  'plain|9d72ae7d0|tailscale|egress_assignments|an_unrouted_refusal_repaired_by_hand_restarts_its_worker|refusal-hand-repair|left: \[\]'
  'plain|9d72ae7d0|tailscale|egress_assignments|a_refusal_restart_lost_with_the_tailscale_worker_is_asked_again_by_the_next|refusal-restart-lost|left: \[\]'
  'plain|9d72ae7d0|tailscale|egress_assignments|a_file_a_launcher_refuses_is_written_again_while_the_settings_are_unchanged|damaged-rewritten|the file is left as a launcher refuses it'
  'plain|9d72ae7d0|tailscale|egress_assignments|a_refusal_restarts_only_a_valid_worker_name_other_than_its_own|refusal-names|restarted names that are no worker'
  'plain|9d72ae7d0|tailscale|egress_assignments|a_refusal_restart_holds_no_retired_port|refusal-no-ports|a refusal.s restart holds a retired port'
  'plain|9d72ae7d0|tailscale|egress_assignments|a_refusal_restart_that_keeps_failing_is_given_up|refusal-given-up|still pending after three failures'
  'plain|9d72ae7d0|tailscale|egress_run_in_place|a_routed_launcher_records_its_refusal_of_a_file_it_cannot_read|routed-damaged-recorded|the refusal is not recorded'
  'plain|9d72ae7d0|tailscale|egress_run_in_place|an_unrouted_launcher_started_without_its_file_clears_an_earlier_refusal|missing-file-clears|the refusal outlives the start'
  'plain|07e9ce6fc|tailscale|egress_assignments|a_given_up_refusal_restart_is_tried_again_on_a_file_change_and_by_the_next_process|given-up-file-change|not tried again after the file changed'
  'plain|07e9ce6fc|tailscale|egress_assignments|a_deleted_file_is_written_again_with_its_retired_ports_and_no_restart|deleted-file-kept|the retired ports were dropped'
  'plain|07e9ce6fc|tailscale|egress_assignments|a_fresh_refusal_for_the_same_reason_is_not_taken_as_restarted|fresh-refusal-unmarked|the fresh refusal was taken for the one restarted'
  'plain|07e9ce6fc|tailscale|egress_assignments|a_refusal_restart_whose_note_cannot_be_written_is_asked_once|mark-failed-guard|asked again on every pass'
  'plain|07e9ce6fc|tailscale|egress_run_in_place|a_worker_name_that_is_no_worker_name_records_nothing_outside_the_folder|worker-name-path|a record was written outside the folder'
  'plain|f690714f1|tailscale|egress_assignments|a_retired_ports_future_since_is_read_as_now_and_listed|future-time-clamped|the future time is not listed'
  'plain|cedcfac88|tailscale|egress_assignments|a_routed_worker_that_timed_out_on_a_missing_file_is_restarted_once_it_is_written|missing-file-recorded|the timeout is not recorded'
)

# `cargo test` of one test, by TARGET and NAME, in the crate's folder under ROOT.
one_test() {
  local root=$1 which=$2 target=$3 name=$4 folder selector
  case "$which" in netns-run) folder=$crate ;; *) folder=tailscale ;; esac
  case "$target" in lib) selector=(--lib) ;; *) selector=(--test "$target") ;; esac
  (cd "$root/$folder" && cargo test --locked "${selector[@]}" -- --exact "$name" --nocapture)
}

# Runs the demonstrations of phase $1 against their bases.
demonstrate() {
  local demo phase base which target name check want log
  for demo in "${demos[@]}"; do
    IFS='|' read -r phase base which target name check want <<<"$demo"
    [ "$phase" = "$1" ] || continue
    tree_for "$base" "$which"
    if [ "$target" = lib ] && ! with_proof "$tree" "${name%%::*}"; then
      bad "$name: $base has no src/${name%%::*}.rs to add its test to"
      continue
    fi
    log="$logs/base-${name//::/-}.log"
    one_test "$tree" "$which" "$target" "$name" >"$log" 2>&1
    if [ $? = 0 ]; then
      bad "$name passes on $base too: it shows nothing"
    elif ! grep -q "^test $name" "$log"; then
      bad "$name did not run against $base (log: $log)"
    elif ! grep -qx "netns-run-check: $check" "$log"; then
      bad "$name failed on $base before its check ($check): $(grep -m1 -A3 'panicked at' "$log")"
    elif grep -qx "netns-run-passed: ${name##*::}" "$log"; then
      bad "$name says it passed on $base"
    elif ! grep -qE -- "$want" "$log"; then
      bad "$name failed on $base, but not as the hole shows ($want): $(grep -m1 -A4 'panicked at' "$log")"
    else
      echo "ok   $name fails on $base at $check: $(grep -m1 -oE -- "$want.{0,80}" "$log")"
    fi
  done
}

echo "== each fix's test fails on the code before it, at its check"
demonstrate plain

echo "== the tailscale launcher's demonstrated tests pass, at $(git rev-parse --short HEAD)"
page_stub .
for demo in "${demos[@]}"; do
  IFS='|' read -r _ _ which target name _ _ <<<"$demo"
  [ "$which" = tailscale ] || continue
  log="$logs/new-$name.log"
  one_test . tailscale "$target" "$name" >"$log" 2>&1
  code=$?
  if [ $code = 0 ] && grep -qx "netns-run-passed: $name" "$log"; then
    echo "ok   tailscale::$target::$name"
  else
    bad "tailscale::$target::$name exited $code or printed no netns-run-passed marker (log: $log): $(grep -m1 -A4 'panicked at' "$log")"
  fi
done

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

echo "== every Linux integration test and every demonstrated test of the crate reached its end"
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
for demo in "${demos[@]}"; do
  IFS='|' read -r _ _ which target name _ _ <<<"$demo"
  [ "$which" = netns-run ] && [ "$target" = lib ] || continue
  if grep -qx "netns-run-passed: ${name##*::}" "$logs/new.log"; then
    echo "ok   lib::$name"
  else
    bad "lib::$name printed no netns-run-passed marker"
  fi
done

if [ -n "${NETNS_RUN_FALLBACK_SETUP:-}" ]; then
  echo "== the fixes that need the fallback devices fail on the code before them"
  demonstrate tunnels
fi

[ $failed = 0 ] && echo "PASS" || echo "FAILED"
exit $failed
