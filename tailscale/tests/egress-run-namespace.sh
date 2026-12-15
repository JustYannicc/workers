#!/bin/sh
# Proves `tailscale egress-run` on Linux, in a container: builds the binary, then, as an
# unprivileged user, starts commands through it against a stand-in engine and stand-in gates on
# the container's loopback. Shows that an unassigned command keeps its pid (exec), that a routed
# one reaches the engine's port and its route's gates and nothing else (no other loopback port,
# no other address, no name server), that `on_down: direct` uses the fallback gates, that a
# missing route refuses to start, and that SIGTERM reaches the worker.
#
# Needs Docker. Not part of `cargo test`. Run from anywhere:
#
#   tailscale/tests/egress-run-namespace.sh            # build and prove
#   CLIPPY=1 tailscale/tests/egress-run-namespace.sh   # also clippy the Linux-only code
#
# Docker's default seccomp profile refuses unprivileged user namespaces, so the container runs
# with `seccomp=unconfined`; the commands themselves run as an ordinary user. Cargo's registry
# and target folder are kept in two Docker volumes (iii-tailscale-egress-run-*) between runs;
# `docker volume rm` them to start clean.
set -eu

crate=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$crate/.." && pwd)
image=docker.io/library/rust:1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85

exec docker run --rm --platform linux/amd64 \
  --security-opt seccomp=unconfined \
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
