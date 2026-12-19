#!/bin/sh
# Proves `tailscale egress-run` on Linux, in a container: builds the binary, then, as an
# unprivileged user, starts commands through it against a stand-in engine and stand-in gates on
# the container's loopback. Shows that an unassigned command keeps its pid (exec), that a routed
# one reaches the engine's port and its proxy front and nothing else (no other loopback port, no
# other address, no name server), that its front sends allowed destinations straight out and the
# rest to its route's gates (only while the socket each connection reaches is this user's own), that
# refusals exit with their documented codes, that SIGTERM, SIGHUP and SIGQUIT reach the worker
# once each, and that the worker keeps the signal mask it was started with. Then it tries each way
# out a routed worker might take (the host's System V IPC, POSIX message queues and syslog
# socket among them, and a gate port another user took, or takes the moment the gate stops) and
# prints the escapes table: case, command, result.
#
# Needs Docker. Not part of `cargo test`. Run from anywhere:
#
#   tailscale/tests/egress-run-namespace.sh            # build and prove
#   CLIPPY=1 tailscale/tests/egress-run-namespace.sh   # also clippy the Linux-only code
#
# Docker's default seccomp profile refuses unprivileged user namespaces, so the container runs
# with `seccomp=unconfined`, and Docker's masks over /proc keep a namespace from mounting a /proc
# of its own, so it runs with `systempaths=unconfined`; where AppArmor confines containers
# (Ubuntu), Docker's profile refuses the namespace's own mounts, so `apparmor=unconfined`. No
# capability is added, and the commands themselves run as an ordinary user. Cargo's registry and target folder are kept in two Docker volumes
# (iii-tailscale-egress-run-*) between runs; `docker volume rm` them to start clean.
set -eu

crate=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$crate/.." && pwd)
image=docker.io/library/rust:1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85

exec docker run --rm --platform linux/amd64 \
  --security-opt seccomp=unconfined \
  --security-opt systempaths=unconfined \
  --security-opt apparmor=unconfined \
  -v "$repo/tailscale:/src/tailscale:ro" \
  -v "$repo/crates:/src/crates:ro" \
  -v iii-tailscale-egress-run-registry:/usr/local/cargo/registry \
  -v iii-tailscale-egress-run-target:/target \
  -e CARGO_TARGET_DIR=/target \
  -e CARGO_PROFILE_DEV_DEBUG=0 \
  -e CARGO_PROFILE_TEST_DEBUG=0 \
  -e CARGO_INCREMENTAL=0 \
  -e SKIP_UI_BUILD=1 \
  -e CLIPPY="${CLIPPY:-}" \
  "$image" bash /src/tailscale/tests/egress_run/in_container.sh
