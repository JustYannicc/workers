#!/bin/bash
# The proof itself, as an ordinary user. Prints `ok …` per check and exits non-zero on the
# first that fails.
set -uo pipefail

bin=/opt/egress/tailscale
state=$(mktemp -d)
export III_TAILSCALE_STATE_DIR=$state
export III_URL=ws://127.0.0.1:49300
host_ip=$(hostname -I | awk '{print $1}')
failed=0

ok() { echo "ok   $*"; }
bad() {
  echo "FAIL $*"
  failed=1
}

# Stand-ins: the engine, a route's gates and its fallback gates on the host's loopback; a
# service on the host's loopback no worker may reach, and one on the container's own address.
python3 /opt/egress/servers.py engine=127.0.0.1:49300 \
  gate-socks5=127.0.0.1:41055 gate-http=127.0.0.1:41056 \
  fallback-socks5=127.0.0.1:41057 fallback-http=127.0.0.1:41058 \
  other-loopback=127.0.0.1:41099 host-address="$host_ip":41098 >"$state/servers.log" &
servers=$!
trap 'kill $servers 2>/dev/null; rm -rf "$state"' EXIT
for _ in $(seq 50); do grep -q ready "$state/servers.log" 2>/dev/null && break; sleep 0.1; done

cat >"$state/egress-assignments.json" <<'JSON'
{
  "written_at": 1765432100,
  "routes": {
    "home": { "socks5_port": 41055, "http_port": 41056,
              "direct": { "socks5_port": 41057, "http_port": 41058 } }
  },
  "assignments": {
    "scraper": { "route": "home", "on_down": "fail" },
    "fetcher": { "route": "home", "on_down": "direct" },
    "lost": { "route": "gone", "on_down": "fail" }
  }
}
JSON
chmod 600 "$state/egress-assignments.json"

echo "-- an unassigned command runs in place"
III_WORKER_NAME=plain "$bin" egress-run -- 'echo "$$"; tr "\0" " " </proc/$$/cmdline' >"$state/exec.out" &
launcher=$!
wait $launcher
inner_pid=$(head -n 1 "$state/exec.out")
[ "$inner_pid" = "$launcher" ] && ok "one argument: /bin/sh -c in place, pid $launcher kept" \
  || bad "pid changed: launcher $launcher, command $inner_pid"
cmdline=$(tail -n 1 "$state/exec.out")
case "$cmdline" in "/bin/sh -c "*) ok "its cmdline is the command's: $cmdline" ;; *) bad "cmdline: $cmdline" ;; esac
"$bin" egress-run -- sh -c 'echo "$$"' >"$state/argv.out" &
launcher=$!
wait $launcher
[ "$(cat "$state/argv.out")" = "$launcher" ] && ok "several arguments: exec'd as given, no name, pid kept" \
  || bad "argv exec changed the pid"

# Run inside the namespace: tries each address and prints what it saw. Interfaces come from
# /proc/net/dev, which lists the reader's own namespace (/sys/class/net is the container's).
probe='
reach() { timeout 3 bash -c "exec 3<>/dev/tcp/$1/$2 && head -n 1 <&3" 2>/dev/null || echo unreachable; }
echo "interfaces: $(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " " | tr "\n" " ")"
echo "engine: $(reach 127.0.0.1 49300)"
echo "socks5: $(reach 127.0.0.1 "${ALL_PROXY##*:}")"
echo "http: $(reach 127.0.0.1 "${HTTP_PROXY##*:}")"
echo "other-loopback: $(reach 127.0.0.1 41099)"
echo "host-address: $(reach '"$host_ip"' 41098)"
echo "internet: $(reach 1.1.1.1 443)"
echo "dns: $(timeout 5 getent hosts example.com >/dev/null 2>&1 && echo resolved || echo unresolved)"
echo "env: ALL_PROXY=$ALL_PROXY all_proxy=$all_proxy HTTP_PROXY=$HTTP_PROXY HTTPS_PROXY=$HTTPS_PROXY https_proxy=$https_proxy NO_PROXY=$NO_PROXY NODE_USE_ENV_PROXY=$NODE_USE_ENV_PROXY III_URL=$III_URL"
'

expect() {
  local file=$1 key=$2 want=$3
  local got
  got=$(grep "^$key: " "$file" | head -n 1 | cut -d' ' -f2-)
  [ "$got" = "$want" ] && ok "$key: $got" || bad "$key: wanted '$want', got '$got'"
}

echo "-- an assigned command (on_down fail) reaches the engine and its route's gates, nothing else"
III_WORKER_NAME=scraper "$bin" egress-run -- bash -c "$probe" >"$state/routed.out" 2>&1
echo "   exit $?"
expect "$state/routed.out" interfaces "lo "
expect "$state/routed.out" engine engine
expect "$state/routed.out" socks5 gate-socks5
expect "$state/routed.out" http gate-http
expect "$state/routed.out" other-loopback unreachable
expect "$state/routed.out" host-address unreachable
expect "$state/routed.out" internet unreachable
expect "$state/routed.out" dns unresolved
grep '^env: ' "$state/routed.out" | sed 's/^/     /'
grep -q 'ALL_PROXY=socks5h://127.0.0.1:41055 .*HTTPS_PROXY=http://127.0.0.1:41056 .*NO_PROXY=127.0.0.1,localhost NODE_USE_ENV_PROXY=1 III_URL=ws://127.0.0.1:49300' "$state/routed.out" \
  && ok "proxies are the route's gates, the engine stays direct" || bad "proxy variables"

echo "-- on_down direct uses the route's fallback gates"
III_WORKER_NAME=fetcher "$bin" egress-run -- bash -c "$probe" >"$state/direct.out" 2>&1
expect "$state/direct.out" socks5 fallback-socks5
expect "$state/direct.out" http fallback-http
expect "$state/direct.out" internet unreachable

echo "-- an assigned worker whose route is missing does not start"
III_WORKER_NAME=lost "$bin" egress-run -- sh -c 'echo STARTED' >"$state/lost.out" 2>&1
code=$?
sed 's/^/     /' "$state/lost.out"
[ $code = 78 ] && ! grep -q STARTED "$state/lost.out" && ok "refused with exit 78" || bad "exit $code"

echo "-- SIGTERM to the launcher reaches the routed worker, and its exit is the launcher's"
III_WORKER_NAME=scraper "$bin" egress-run -- bash -c 'trap "echo got-term; exit 3" TERM; echo started; while :; do sleep 0.1; done' >"$state/term.out" 2>&1 &
launcher=$!
for _ in $(seq 100); do grep -q started "$state/term.out" && break; sleep 0.1; done
kill -TERM $launcher
wait $launcher
code=$?
[ $code = 3 ] && grep -q got-term "$state/term.out" && ok "worker trapped TERM, launcher exited 3" \
  || bad "exit $code: $(cat "$state/term.out")"
command -v pgrep >/dev/null || bad "pgrep is missing"
leftover=$(pgrep -u "$(id -u)" -f 'egress-run|while :' || true)
[ -z "$leftover" ] && ok "nothing left running" || bad "left running: $leftover"

[ $failed = 0 ] && echo "PASS" || echo "FAILED"
exit $failed
