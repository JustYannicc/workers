#!/bin/bash
# Run by ../egress-run-namespace.sh inside the container, as root: builds the binary from a copy
# of the sources, then runs scenario.sh as an ordinary user.
set -euo pipefail

mkdir -p /work/crates
tar -C /src --exclude='tailscale/target' --exclude='*/node_modules' \
  -cf - tailscale crates/console-ui crates/config-client crates/netns-run | tar -C /work -xf -
cd /work/tailscale
# The page is embedded at build time and not needed here; stand-ins when it was never built.
if [ ! -f ui/dist/page.js ]; then
  mkdir -p ui/dist
  echo 'export {};' >ui/dist/page.js
  echo '[data-iii-ui="tailscale"]{}' >ui/dist/styles.css
fi

echo "== build ($(rustc --version), $(unshare --version))"
unshare --help | grep -E -- '--(user|map-root-user|net|mount|ipc|uts|pid|fork|mount-proc|kill-child)\b' | sed 's/^/   /'
cargo build --locked --bin tailscale --example direct_fallback 2>&1 | tail -n 2
if [ -n "${CLIPPY:-}" ]; then
  echo "== clippy (linux)"
  rustup component add clippy >/dev/null 2>&1
  cargo clippy --locked --all-targets -- -D warnings 2>&1 | grep -vE '^ +(Compiling|Checking) '
fi

install -d -m 0755 /opt/egress
install -m 0755 "$CARGO_TARGET_DIR/debug/tailscale" /opt/egress/tailscale
install -m 0755 "$CARGO_TARGET_DIR/debug/examples/direct_fallback" /opt/egress/direct_fallback
install -m 0755 tests/egress_run/scenario.sh tests/egress_run/servers.py /opt/egress/
useradd --create-home --uid 1000 runner 2>/dev/null || true
useradd --create-home --uid 1001 intruder 2>/dev/null || true
# Where a host resolver's socket would be (nscd); the scenario serves a stand-in there.
install -d -o runner -g runner /run/nscd
# The host's syslog socket, which root serves for everyone.
python3 /opt/egress/servers.py unix:syslog=/dev/log >/tmp/syslog.log 2>&1 &
for _ in $(seq 50); do [ -S /dev/log ] && break; sleep 0.1; done
chmod 666 /dev/log
# A name that resolves on the host only, for an allow_direct entry given by name.
echo "$(hostname -I | awk '{print $1}') allowed.test" >>/etc/hosts
# Another user takes a route's gate ports while the tailscale worker is not running.
setpriv --reuid=1001 --regid=1001 --init-groups --reset-env \
  python3 /opt/egress/servers.py socks:intruder-socks5=127.0.0.1:41065 http:intruder-http=127.0.0.1:41066 \
  >/tmp/intruder.log 2>&1 &
for _ in $(seq 50); do grep -q ready /tmp/intruder.log 2>/dev/null && break; sleep 0.1; done
# The tailscale worker's gates of route `racing`, as the runner, and another user lying in wait to
# take their ports the moment they are let go; the scenario stops the gates (by the pid here).
setpriv --reuid=1000 --regid=1000 --init-groups --reset-env \
  python3 /opt/egress/servers.py socks:racing-socks5=127.0.0.1:41085 http:racing-http=127.0.0.1:41086 \
  >/tmp/racing.log 2>&1 &
echo $! >/tmp/racing.pid
for _ in $(seq 50); do grep -q ready /tmp/racing.log 2>/dev/null && break; sleep 0.1; done
setpriv --reuid=1001 --regid=1001 --init-groups --reset-env \
  python3 /opt/egress/servers.py wait-socks:intruder-racing-socks5=127.0.0.1:41085 wait-http:intruder-racing-http=127.0.0.1:41086 \
  >/tmp/lying-in-wait.log 2>&1 &
chmod 644 /tmp/racing.pid
echo "== scenario, as $(id -un 1000) (uid 1000)"
exec setpriv --reuid=1000 --regid=1000 --init-groups --reset-env \
  env PATH=/usr/local/bin:/usr/bin:/bin HOME=/home/runner bash /opt/egress/scenario.sh
