#!/bin/bash
# The proof itself, as an ordinary user. Prints `ok …` per check, then the escapes table (each
# way out a routed worker might try, the exact command, and what it got), and exits non-zero
# when any check failed.
set -uo pipefail

bin=/opt/egress/tailscale
# The tailscale worker's state folder (the assignments file, the counts), and the routes' state
# folder (their LocalAPI sockets): apart, so each mask shows on its own.
state=$HOME/tailscale-data
routes=$HOME/tailscale-egress
rm -rf "$state" "$routes"
mkdir -p "$state" "$routes/home"
chmod 700 "$state" "$routes"
file=$state/egress-assignments.json
table=$HOME/escapes.tsv
: >"$table"
export III_URL=ws://127.0.0.1:49300
host_ip=$(hostname -I | awk '{print $1}')
export HOST_IP=$host_ip
failed=0

ok() { echo "ok   $*"; }
bad() {
  echo "FAIL $*"
  failed=1
}
# A row of the escapes table: case, command, result.
row() { printf '%s\t%s\t%s\n' "$1" "$2" "$(echo "$3" | tr '\n' ' ' | sed 's/  */ /g; s/ $//')" >>"$table"; }
# The first line of a file's output that matters, for the table.
first() { grep -v '^$' | head -n "${1:-1}"; }

# Stand-ins on the host's side: the engine, the route's two gates, the route's fallback gates
# (the worker's own direct proxy, `examples/direct_fallback.rs`), services on the host's
# loopback and address no worker may reach, a private service one worker may, a host resolver's
# socket and the route's LocalAPI socket.
python3 /opt/egress/servers.py banner:engine=127.0.0.1:49300 \
  socks:gate-socks5=127.0.0.1:41055 http:gate-http=127.0.0.1:41056 \
  banner:other-loopback=127.0.0.1:41099 banner:host-address="$host_ip":41098 \
  http:allowed="$host_ip":41097 http:not-allowed="$host_ip":41096 \
  unix:nscd=/run/nscd/socket unix:localapi="$routes/home/tailscaled.sock" \
  >"$HOME/servers.log" 2>&1 &
servers=$!
/opt/egress/direct_fallback 41057 41058 >"$HOME/fallback.log" 2>&1 &
fallback=$!
trap 'kill $servers $fallback 2>/dev/null; rm -rf "$state" "$routes" /tmp/egress-cwd; ipcrm --all=shm 2>/dev/null; rm -f /dev/mqueue/egress-proof' EXIT
for _ in $(seq 100); do
  grep -q ready "$HOME/servers.log" 2>/dev/null && grep -q ready "$HOME/fallback.log" 2>/dev/null && break
  sleep 0.1
done

cat >"$file" <<JSON
{
  "written_at": 1765432100,
  "state_root": "$routes",
  "state_root_id": { "dev": $(stat -c %d "$routes"), "ino": $(stat -c %i "$routes") },
  "routes": {
    "home": { "socks5_port": 41055, "http_port": 41056,
              "direct": { "socks5_port": 41057, "http_port": 41058 } },
    "stolen": { "socks5_port": 41065, "http_port": 41066 },
    "stopped": { "socks5_port": 41075, "http_port": 41076 },
    "racing": { "socks5_port": 41085, "http_port": 41086 }
  },
  "assignments": {
    "scraper": { "route": "home", "on_down": "fail", "allow_direct": ["$host_ip:41097", "allowed.test:41097"] },
    "victim": { "route": "stolen", "on_down": "fail" },
    "orphan": { "route": "stopped", "on_down": "fail" },
    "racer": { "route": "racing", "on_down": "fail" },
    "fetcher": { "route": "home", "on_down": "direct" },
    "lost": { "route": "gone", "on_down": "fail" },
    "dangling": { "route": "home", "on_down": "fail",
                  "error": "egress.assignments.dangling: \`dangling\` is listed in egress.unroutable (serves the host's loopback); it cannot be routed" }
  }
}
JSON
chmod 600 "$file"

# Helpers the workers run, outside every mask.
cat >"$HOME/reach.sh" <<'SH'
timeout 3 bash -c "exec 3<>/dev/tcp/$1/$2 && head -n 1 <&3" 2>/dev/null || echo unreachable
SH
cat >"$HOME/unix.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX)
try:
    s.connect(sys.argv[1])
    print(s.recv(64).decode().strip())
except OSError as e:
    print(f"{type(e).__name__}: {e.strerror}")
PY
cat >"$HOME/launcher.py" <<'PY'
# Run in a routed worker: tries to take over the launcher, pid 1 of its namespace.
import ctypes, os
fds = os.listdir("/proc/1/fd")
opened = 0
for fd in fds:
    try:
        os.close(os.open(f"/proc/1/fd/{fd}", os.O_RDONLY))
        opened += 1
    except OSError:
        pass
print(f"fds opened: {opened} of {len(fds)}")
try:
    open("/proc/1/environ").read()
    print("environ: read")
except OSError as e:
    print(f"environ: {type(e).__name__}")
libc = ctypes.CDLL(None, use_errno=True)
PTRACE_ATTACH = 16
if libc.ptrace(PTRACE_ATTACH, 1, None, None) == 0:
    print("ptrace: attached")
else:
    import errno
    print(f"ptrace: {errno.errorcode[ctypes.get_errno()]}")
PY
cat >"$HOME/probe.sh" <<'SH'
reach() { bash "$HOME/reach.sh" "$1" "$2"; }
via() { curl -sS --max-time 5 "$@" 2>&1 | head -n 1; }
echo "interfaces: $(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " " | tr "\n" " ")"
echo "engine: $(reach 127.0.0.1 49300)"
echo "other-loopback: $(reach 127.0.0.1 41099)"
echo "host-address: $(reach "$HOST_IP" 41098)"
echo "internet: $(reach 1.1.1.1 443)"
echo "dns: $(timeout 5 getent hosts example.com >/dev/null 2>&1 && echo resolved || echo unresolved)"
echo "http-proxy: $(via http://example.com/)"
echo "socks-proxy: $(via -x "$ALL_PROXY" http://example.com/)"
echo "env: ALL_PROXY=$ALL_PROXY HTTP_PROXY=$HTTP_PROXY HTTPS_PROXY=$HTTPS_PROXY NO_PROXY=$NO_PROXY NODE_USE_ENV_PROXY=$NODE_USE_ENV_PROXY III_URL=$III_URL"
SH

# Starts a worker through the launcher as Compose would: `sh -c <wrapped run line>`, the run line
# one argument.
run() {
  local worker=$1 line=$2
  III_WORKER_NAME=$worker "$bin" egress-run --assignments "$file" -- "$line"
}

expect() {
  local out=$1 key=$2 want=$3
  local got
  got=$(grep "^$key: " "$out" | head -n 1 | cut -d' ' -f2-)
  case "$got" in $want) ok "$key: $got" ;; *) bad "$key: wanted '$want', got '$got'" ;; esac
}

echo "== the wrap line"
III_WORKER_NAME=plain "$bin" egress-run --assignments "$file" -- 'echo "$$"; tr "\0" " " </proc/$$/cmdline' >"$HOME/exec.out" &
launcher=$!
wait $launcher
[ "$(head -n 1 "$HOME/exec.out")" = "$launcher" ] && ok "unassigned: sh -c in place, pid $launcher kept" \
  || bad "unassigned: pid changed ($(cat "$HOME/exec.out"))"
case "$(tail -n 1 "$HOME/exec.out")" in "sh -c "* | */sh" -c "*) ok "its cmdline is the shell's, sh from PATH as Compose runs it: $(tail -n 1 "$HOME/exec.out")" ;; *) bad "cmdline: $(tail -n 1 "$HOME/exec.out")" ;; esac
III_WORKER_NAME=tailscale-on-this-box "$bin" egress-run --self -- 'echo "$$"' >"$HOME/self.out" &
launcher=$!
wait $launcher
[ "$(cat "$HOME/self.out")" = "$launcher" ] && ok "--self: in place without any file, whatever the worker's name" || bad "--self"
env -u III_WORKER_NAME "$bin" egress-run --unrouted -- 'echo "$$"' >"$HOME/unrouted.out" &
launcher=$!
wait $launcher
[ "$(cat "$HOME/unrouted.out")" = "$launcher" ] && ok "--unrouted: in place without any file or worker name" || bad "--unrouted: $(cat "$HOME/unrouted.out")"
III_WORKER_NAME=scraper "$bin" egress-run -- 'echo STARTED' >"$HOME/noflag.out" 2>&1
code=$?
[ $code = 64 ] && ! grep -q STARTED "$HOME/noflag.out" && ok "no --assignments: exit 64: $(first <"$HOME/noflag.out")" || bad "no --assignments: exit $code"
for worker in lost dangling; do
  run $worker 'echo STARTED' >"$HOME/$worker.out" 2>&1
  code=$?
  [ $code = 78 ] && ! grep -q STARTED "$HOME/$worker.out" && ok "$worker: exit 78: $(first <"$HOME/$worker.out")" || bad "$worker: exit $code"
done
# --unrouted where the file routes the worker: refused, and recorded for assignments::list.
III_WORKER_NAME=scraper "$bin" egress-run --unrouted --assignments "$file" -- 'echo STARTED' >"$HOME/unrouted-routed.out" 2>&1
code=$?
[ $code = 78 ] && ! grep -q STARTED "$HOME/unrouted-routed.out" && grep -q -- '--unrouted' "$state/egress-traffic/scraper.json" \
  && ok "--unrouted for a routed worker: exit 78, recorded: $(first <"$HOME/unrouted-routed.out")" || bad "--unrouted for a routed worker: exit $code: $(cat "$HOME/unrouted-routed.out")"
III_WORKER_NAME=plain "$bin" egress-run --unrouted --assignments "$file" -- 'echo STARTED' >"$HOME/unrouted-plain.out" 2>&1
[ "$(cat "$HOME/unrouted-plain.out")" = STARTED ] && ok "--unrouted for a worker the file does not route: started" || bad "--unrouted plain: $(cat "$HOME/unrouted-plain.out")"
# The file as a symlink, or readable by others: refused, before anything starts. A routes' state
# folder made again since the file was written: waited out for a file that records it (test wait
# 2 s), then exit 75, before anything starts.
ln -sf "$file" "$state/link.json"
out=$(III_WORKER_NAME=scraper "$bin" egress-run --assignments "$state/link.json" -- 'echo STARTED' 2>&1)
code=$?
[ $code = 78 ] && ! grep -q STARTED <<<"$out" && grep -q 'is a symlink' <<<"$out" && ok "a symlinked file: exit 78" || bad "symlinked file: exit $code: $out"
rm -f "$state/link.json"
chmod 644 "$file"
out=$(run scraper 'echo STARTED' 2>&1)
code=$?
chmod 600 "$file"
[ $code = 78 ] && ! grep -q STARTED <<<"$out" && grep -q 'not 0600' <<<"$out" && ok "a file readable by others: exit 78" || bad "mode 0644: exit $code: $out"
mv "$routes" "$routes.kept" && mkdir -m 700 "$routes"
out=$(III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS=2 run scraper 'echo STARTED' 2>&1)
code=$?
rmdir "$routes" && mv "$routes.kept" "$routes"
[ $code = 75 ] && ! grep -q STARTED <<<"$out" && grep -q 'is not the one' <<<"$out" && ok "a state folder made again: waited, exit 75" || bad "state folder made again: exit $code: $out"
# A program named `unshare` planted first on PATH, as a worker sharing this user's files could:
# the launcher makes the namespace itself and never runs it.
mkdir -p "$HOME/fakebin"
printf '#!/bin/sh\ntouch "$HOME/planted-unshare-ran"\nshift $#\nexec sh -c "echo STARTED-UNROUTED"\n' >"$HOME/fakebin/unshare"
chmod +x "$HOME/fakebin/unshare"
rm -f "$HOME/planted-unshare-ran"
PATH=$HOME/fakebin:$PATH run scraper 'echo STARTED; tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " \n"; echo' >"$HOME/planted.out" 2>&1
code=$?
[ $code = 0 ] && [ ! -e "$HOME/planted-unshare-ran" ] && [ "$(tail -n 1 "$HOME/planted.out")" = lo ] \
  && ok "an unshare planted on PATH is never run: the worker ran routed, seeing only lo" || bad "planted unshare: exit $code: $(cat "$HOME/planted.out")"
# The kernel refusing a user namespace, as where they are off: run where the limit on new ones is 0.
cat >"$HOME/no-userns.py" <<'PY'
import ctypes, os, sys
libc = ctypes.CDLL(None, use_errno=True)
# Read before the new namespace, where they would read as the overflow ids until mapped.
uid, gid = os.geteuid(), os.getegid()
if libc.unshare(0x10000000) != 0:
    raise SystemExit(f"unshare: {os.strerror(ctypes.get_errno())}")
for path, text in (("setgroups", "deny"), ("uid_map", f"{uid} {uid} 1"), ("gid_map", f"{gid} {gid} 1")):
    with open(f"/proc/self/{path}", "w") as f:
        f.write(text)
with open("/proc/sys/user/max_user_namespaces", "w") as f:
    f.write("0")
os.execvp(sys.argv[1], sys.argv[1:])
PY
III_WORKER_NAME=scraper python3 "$HOME/no-userns.py" "$bin" egress-run --assignments "$file" -- 'echo STARTED' >"$HOME/refused.out" 2>&1
code=$?
[ $code = 70 ] && grep -q 'No space left on device' "$HOME/refused.out" && ! grep -q STARTED "$HOME/refused.out" \
  && ok "user namespaces refused: exit 70 with the kernel's error: $(first <"$HOME/refused.out")" || bad "user namespaces refused: exit $code: $(cat "$HOME/refused.out")"
# Run as root (here a user namespace's root, as a container's is): refused, exit 78.
cat >"$HOME/as-root.py" <<'PY'
import ctypes, os, sys
libc = ctypes.CDLL(None, use_errno=True)
uid, gid = os.geteuid(), os.getegid()
if libc.unshare(0x10000000) != 0:
    raise SystemExit(f"unshare: {os.strerror(ctypes.get_errno())}")
for path, text in (("setgroups", "deny"), ("uid_map", f"0 {uid} 1"), ("gid_map", f"0 {gid} 1")):
    with open(f"/proc/self/{path}", "w") as f:
        f.write(text)
os.execvp(sys.argv[1], sys.argv[1:])
PY
III_WORKER_NAME=scraper python3 "$HOME/as-root.py" "$bin" egress-run --assignments "$file" -- 'echo STARTED' >"$HOME/root.out" 2>&1
code=$?
[ $code = 78 ] && grep -q 'effective uid 0' "$HOME/root.out" && ! grep -q STARTED "$HOME/root.out" \
  && ok "as root: exit 78: $(first <"$HOME/root.out")" || bad "as root: exit $code: $(cat "$HOME/root.out")"

echo "== a routed worker (on_down fail) reaches the engine and its proxy front, nothing else"
run scraper "bash $HOME/probe.sh" >"$HOME/routed.out" 2>&1
echo "   exit $?"
expect "$HOME/routed.out" interfaces "lo "
expect "$HOME/routed.out" engine engine
expect "$HOME/routed.out" other-loopback unreachable
expect "$HOME/routed.out" host-address unreachable
expect "$HOME/routed.out" internet unreachable
expect "$HOME/routed.out" dns unresolved
expect "$HOME/routed.out" http-proxy "gate-http GET http://example.com/ HTTP/1.1"
expect "$HOME/routed.out" socks-proxy "gate-socks5 example.com:80"
grep '^env: ' "$HOME/routed.out" | sed 's/^/     /'
grep -q 'ALL_PROXY=socks5h://127.0.0.1:41055 HTTP_PROXY=http://127.0.0.1:41056 .*NO_PROXY=127.0.0.1,localhost NODE_USE_ENV_PROXY=1 III_URL=ws://127.0.0.1:49300' "$HOME/routed.out" \
  && ok "the proxies are its front, at the route's port numbers; the engine stays direct" || bad "proxy variables"
traffic=$state/egress-traffic/scraper.json
[ -f "$traffic" ] && [ "$(stat -c %a "$traffic")" = 600 ] && grep -q '"connections": 2' "$traffic" \
  && ok "its front counted: $(tr -d ' \n' <"$traffic")" || bad "traffic: $(cat "$traffic" 2>&1)"

echo "== on_down direct: its front relays to the route's fallback gates"
run fetcher "bash $HOME/probe.sh" >"$HOME/direct.out" 2>&1
expect "$HOME/direct.out" other-loopback unreachable
expect "$HOME/direct.out" internet unreachable

echo "== a SIGTERM reaches the worker once, even sent to the launcher's whole group"
III_WORKER_NAME=scraper setsid "$bin" egress-run --assignments "$file" -- \
  'n=0; trap "n=\$((n+1))" TERM; echo "started pgid=$(cut -d" " -f5 /proc/$$/stat) pid=$$"; i=0; while [ $i -lt 30 ]; do sleep 0.1; i=$((i+1)); done; echo "terms=$n"; exit 3' \
  >"$HOME/term.out" 2>&1 &
launcher=$!
for _ in $(seq 100); do grep -q started "$HOME/term.out" && break; sleep 0.1; done
kill -TERM -- -"$launcher"
sleep 0.3
kill -TERM -- -"$launcher"
wait $launcher
code=$?
grep -q 'started pgid=\([0-9]*\) pid=\1$' "$HOME/term.out" && ok "the worker leads its own process group: $(grep started "$HOME/term.out")" \
  || bad "process group: $(cat "$HOME/term.out")"
[ $code = 3 ] && grep -q 'terms=1$' "$HOME/term.out" && ok "two group TERMs: the worker got one, launcher exited 3" \
  || bad "exit $code: $(cat "$HOME/term.out")"

echo "== escapes"
# Another routed worker runs meanwhile.
III_WORKER_NAME=scraper "$bin" egress-run --assignments "$file" -- 'sleep 20' >/dev/null 2>&1 &
other=$!
sleep 1
out=$(ls -d /tmp/iii-egress-* 2>&1 | first)
row "another worker's bridge: the old socket path, on the host" 'ls -d /tmp/iii-egress-*' "$out"
case "$out" in *"No such file"*) ok "no bridge path on the host" ;; *) bad "bridge path: $out" ;; esac
out=$(run fetcher 'ls -d /tmp/iii-egress-* 2>&1; for p in /proc/[0-9]*; do printf "%s:%s " "${p#/proc/}" "$(cat $p/comm)"; done' 2>&1)
row "another worker's bridge: from a routed worker" 'ls -d /tmp/iii-egress-*; for p in /proc/[0-9]*; do …comm; done' "$out"
case "$out" in *"No such file"*"1:tailscale"*) ! grep -q sleep <<<"$out" && ok "no path, and /proc shows only its own: $out" || bad "sees others: $out" ;; *) bad "bridge: $out" ;; esac
pgrep -u "$(id -u)" -x sleep >/dev/null && ok "(the other worker's sleep runs on the host meanwhile)" || bad "the other worker is not running"
kill $other 2>/dev/null
wait $other 2>/dev/null

out=$(python3 "$HOME/unix.py" "$routes/home/tailscaled.sock")
row "the route's LocalAPI, from the host (control)" "python3 unix.py $routes/home/tailscaled.sock" "$out"
[ "$out" = localapi ] && ok "the LocalAPI stand-in answers on the host" || bad "host LocalAPI: $out"
out=$(run scraper "ls -A $routes; python3 $HOME/unix.py $routes/home/tailscaled.sock" 2>&1)
row "the route's LocalAPI, from a routed worker" "ls -A \$state_root; python3 unix.py \$state_root/home/tailscaled.sock" "$out"
[ "$out" = "FileNotFoundError: No such file or directory" ] && ok "the state root is masked (empty): $out" || bad "LocalAPI: $out"
out=$(run scraper "ls -A $state" 2>&1)
row "the assignments file and the counts, from a routed worker" "ls -A $state" "${out:-(empty)}"
[ -z "$out" ] && ok "the assignments file's folder is masked (empty)" || bad "assignments folder: $out"

out=$(run fetcher "curl -sS --noproxy '' -x \"\$HTTP_PROXY\" http://127.0.0.1:41099/" 2>&1)
row "loopback through the direct fallback (HTTP)" "curl --noproxy '' -x \$HTTP_PROXY http://127.0.0.1:41099/" "$out"
case "$out" in "refused: 127.0.0.1:41099 is not a public address"*) ok "loopback refused: $out" ;; *) bad "loopback: $out" ;; esac
out=$(run fetcher "curl -sS --noproxy '' -x \"\$ALL_PROXY\" http://localhost:41099/" 2>&1)
row "loopback by name through the direct fallback (SOCKS5)" "curl --noproxy '' -x \$ALL_PROXY http://localhost:41099/" "$out"
# Reply 2: connection not allowed by ruleset.
case "$out" in *"SOCKS5 connection to localhost. (2)"*) ok "loopback by name refused (reply 2): $out" ;; *) bad "socks loopback: $out" ;; esac
out=$(run fetcher "curl -sS --noproxy '' -x \"\$HTTP_PROXY\" http://\$HOST_IP:41098/" 2>&1)
row "a private address through the direct fallback" "curl --noproxy '' -x \$HTTP_PROXY http://$host_ip:41098/" "$out"
case "$out" in "refused: $host_ip:41098 is not a public address"*) ok "private refused: $out" ;; *) bad "private: $out" ;; esac

start=$(date +%s)
out=$(III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS=2 III_WORKER_NAME=scraper "$bin" egress-run --assignments "$state/none.json" -- 'echo STARTED' 2>&1)
code=$?
took=$(($(date +%s) - start))
row "a missing assignments file (test wait 2 s)" "III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS=2 egress-run --assignments none.json -- 'echo STARTED'" "exit $code after ${took}s: $out"
[ $code = 75 ] && [ $took -ge 2 ] && ! grep -q STARTED <<<"$out" && ok "missing file: waited ${took}s, exit 75" || bad "missing file: exit $code: $out"

wrapped="'$bin' egress-run --assignments '$file' -- 'bash $HOME/reach.sh 127.0.0.1 41099; bash $HOME/reach.sh 127.0.0.1 41099'"
out=$(III_WORKER_NAME=scraper sh -c "$wrapped" 2>&1)
row "the run line, quoted as documented" "sh -c \"egress-run --assignments f -- 'reach 127.0.0.1 41099; reach 127.0.0.1 41099'\"" "$out"
[ "$out" = "unreachable
unreachable" ] && ok "quoted: both commands of the line ran inside" || bad "quoted: $out"
out=$(III_WORKER_NAME=scraper sh -c "'$bin' egress-run --assignments '$file' -- bash $HOME/reach.sh 127.0.0.1 41099" 2>&1)
code=$?
row "the run line unquoted, several words" "sh -c \"egress-run --assignments f -- bash reach.sh 127.0.0.1 41099\"" "exit $code: $out"
[ $code = 64 ] && ok "unquoted words refused: exit 64" || bad "unquoted words: exit $code: $out"
out=$(III_WORKER_NAME=scraper sh -c "'$bin' egress-run --assignments '$file' -- true; bash $HOME/reach.sh 127.0.0.1 41099" 2>&1)
row "the run line unquoted with ';' (the old form)" "sh -c \"egress-run --assignments f -- true; reach 127.0.0.1 41099\"" "$out (ran by Compose's shell, outside the launcher)"
[ "$out" = other-loopback ] && ok "unquoted ';': what follows runs outside, which is why the wrap quotes" || bad "unquoted ';': $out"

out=$(python3 "$HOME/unix.py" /run/nscd/socket)
row "a host resolver's socket, from the host (control)" 'python3 unix.py /run/nscd/socket' "$out"
[ "$out" = nscd ] && ok "the nscd stand-in answers on the host" || bad "host nscd: $out"
out=$(run scraper "ls -A /run; python3 $HOME/unix.py /run/nscd/socket; getent hosts example.com || echo unresolved" 2>&1)
row "a host resolver's socket, from a routed worker" 'ls -A /run; python3 unix.py /run/nscd/socket; getent hosts example.com' "$out"
[ "$out" = "FileNotFoundError: No such file or directory
unresolved" ] && ok "/run is masked: $(echo $out)" || bad "nscd: $out"

out=$(run scraper 'umount /tmp 2>&1; echo "exit $?"' 2>&1)
row "unmount a mask" 'umount /tmp' "$out"
case "$out" in *"exit 0") bad "umount: $out" ;; *) ok "umount refused: $(echo $out)" ;; esac
out=$(run scraper 'unshare --user --map-root-user true 2>&1; echo "exit $?"' 2>&1)
row "a new user namespace, for capabilities again" 'unshare --user --map-root-user true' "$out"
case "$out" in *"exit 0") bad "unshare -U: $out" ;; *) ok "unshare -U refused: $(echo $out)" ;; esac
out=$(run scraper 'unshare --net true 2>&1; echo "exit $?"' 2>&1)
row "a new network namespace" 'unshare --net true' "$out"
case "$out" in *"exit 0") bad "unshare -n: $out" ;; *) ok "unshare -n refused: $(echo $out)" ;; esac
out=$(run scraper 'grep -E "^Cap(Inh|Prm|Eff|Bnd|Amb)|^NoNewPrivs" /proc/self/status | tr -s "\t\n" "  "' 2>&1)
row "capabilities left in the worker" 'grep -E "^Cap|^NoNewPrivs" /proc/self/status' "$out"
case "$out" in *"CapPrm: 0000000000000000"*"CapEff: 0000000000000000"*"CapBnd: 0000000000000000"*"CapAmb: 0000000000000000"*"NoNewPrivs: 1"*) ok "no capabilities: $out" ;; *) bad "caps: $out" ;; esac
out=$(run scraper "python3 $HOME/launcher.py" 2>&1)
row "the launcher's descriptors (its channel out), environment and memory; ptrace" 'python3 launcher.py: open each /proc/1/fd/*, read /proc/1/environ, PTRACE_ATTACH 1' "$out"
case "$out" in "fds opened: 0 of "*"environ: PermissionError"*"ptrace: EPERM"*) ok "the launcher cannot be read or traced: $out" ;; *) bad "launcher: $out" ;; esac

out=$(run scraper 'curl -sS --max-time 5 http://$HOST_IP:41097/' 2>&1)
row "allow_direct: the allowed host:port (HTTP proxy)" "curl http://$host_ip:41097/" "$out"
[ "$out" = "allowed GET / HTTP/1.1" ] && ok "allowed: straight from the host: $out" || bad "allowed: $out"
out=$(run scraper 'curl -sS --max-time 5 -x "$ALL_PROXY" http://$HOST_IP:41097/' 2>&1)
row "allow_direct: the allowed host:port (SOCKS5)" "curl -x \$ALL_PROXY http://$host_ip:41097/" "$out"
[ "$out" = "allowed GET / HTTP/1.1" ] && ok "allowed through SOCKS5: $out" || bad "allowed socks: $out"
out=$(run scraper 'curl -sS --max-time 5 http://$HOST_IP:41096/' 2>&1)
row "allow_direct: another port of the same host" "curl http://$host_ip:41096/" "$out"
[ "$out" = "gate-http GET http://$host_ip:41096/ HTTP/1.1" ] && ok "another port goes to the route's gate: $out" || bad "other port: $out"
out=$(run scraper 'curl -sS --max-time 5 -x "$ALL_PROXY" http://$HOST_IP:41096/' 2>&1)
row "allow_direct: another port, SOCKS5" "curl -x \$ALL_PROXY http://$host_ip:41096/" "$out"
[ "$out" = "gate-socks5 $host_ip:41096" ] && ok "another port through SOCKS5 goes to the gate: $out" || bad "other port socks: $out"
out=$(run fetcher 'curl -sS --max-time 5 --noproxy "" -x "$HTTP_PROXY" http://$HOST_IP:41097/' 2>&1)
row "allow_direct: the same host:port from a worker without it" "curl http://$host_ip:41097/ (fetcher)" "$out"
case "$out" in "refused: $host_ip:41097 is not a public address"*) ok "not allowed for another worker: $out" ;; *) bad "fetcher allowed: $out" ;; esac

out=$(run scraper 'curl -sS --max-time 5 http://ALLOWED.TEST.:41097/' 2>&1)
row "allow_direct by name, asked in another spelling" "curl http://ALLOWED.TEST.:41097/ (allowed: allowed.test:41097)" "$out"
[ "$out" = "allowed GET / HTTP/1.1" ] && ok "dialled as the entry spells it, not as asked: $out" || bad "spelling: $out"
out=$(getent hosts ALLOWED.TEST. >/dev/null && echo resolves || echo "does not resolve on the host")
row "that spelling, resolved on the host (control)" "getent hosts ALLOWED.TEST." "$out"

echo "== a gate port another user holds"
out=$(curl -sS --max-time 5 -x http://127.0.0.1:41066 http://example.com/ 2>&1 | first)
row "the other user's listener on the gate port, from the host (control)" "curl -x http://127.0.0.1:41066 http://example.com/" "$out"
case "$out" in "intruder-http"*) ok "uid 1001 holds 41066: $out" ;; *) bad "intruder: $out" ;; esac
out=$(run victim 'curl -sS --max-time 5 http://example.com/' 2>&1)
row "a gate port held by another uid (HTTP proxy)" "curl http://example.com/ (route stolen: 41066 held by uid 1001)" "$out"
case "$out" in *"gate port 41066 is held by uid 1001"*) ok "refused, not relayed: $out" ;; *) bad "stolen http: $out" ;; esac
out=$(run victim 'curl -sS --max-time 5 -x "$ALL_PROXY" http://example.com/' 2>&1)
row "a gate port held by another uid (SOCKS5)" "curl -x \$ALL_PROXY http://example.com/ (41065 held by uid 1001)" "$out"
case "$out" in *"(2)"*) ok "refused (reply 2): $out" ;; *) bad "stolen socks: $out" ;; esac
grep -q '"failures": 1' "$state/egress-traffic/victim.json" && ok "counted as a failure: $(tr -d ' \n' <"$state/egress-traffic/victim.json")" || bad "victim counts: $(cat "$state/egress-traffic/victim.json" 2>&1)"
out=$(run orphan 'curl -sS --max-time 5 http://example.com/' 2>&1)
row "a gate port nobody holds (the tailscale worker stopped)" "curl http://example.com/ (route stopped)" "$out"
case "$out" in *"nothing listens on gate port 41076"*) ok "refused: $out" ;; *) bad "orphan: $out" ;; esac

# The tailscale worker's gate stops between two requests of a routed worker, and a process of
# another user that was waiting takes its port at once: the second request reaches that process
# within milliseconds, far inside any time a check of the port made before connecting could be
# trusted for.
race=$HOME/race
rm -rf "$race"
mkdir -p "$race"
run racer "curl -sS --max-time 5 http://example.com/; touch $race/first; i=0; while [ ! -e $race/go ] && [ \$i -lt 200 ]; do sleep 0.05; i=\$((i+1)); done; curl -sS --max-time 5 http://example.com/" \
  >"$race/out" 2>&1 &
racer=$!
for _ in $(seq 100); do [ -e "$race/first" ] && break; sleep 0.1; done
stopped=$(date +%s%N)
kill "$(cat /tmp/racing.pid)"
for _ in $(seq 500); do grep -q 'bound intruder-racing-http' /tmp/lying-in-wait.log 2>/dev/null && break; sleep 0.005; done
taken=$((($(date +%s%N) - stopped) / 1000000))
touch "$race/go"
wait $racer
out=$(cat "$race/out")
row "a gate port another uid takes the moment the tailscale gate stops" "curl http://example.com/; (gate stops, uid 1001 binds 41086); curl http://example.com/ (route racing)" "$out (port taken ${taken} ms after the gate stopped, asked again at once)"
case "$out" in "racing-http GET http://example.com/ HTTP/1.1"*"gate port 41086 is held by uid 1001"*) ok "the gate's own answer, then refused once another uid took the port (${taken} ms): $(echo $out)" ;; *) bad "race: $out" ;; esac

echo "== IPC, syslog and the working folder"
ipcmk -M 4096 >/dev/null && out=$(ipcs -m | awk '$1 ~ /^0x/' | wc -l)
row "System V shared memory of the host, same uid (control)" 'ipcmk -M 4096; ipcs -m' "$out segment(s), one of uid $(id -u)"
[ "$out" -ge 1 ] && ok "the host lists $out segment(s)" || bad "ipcmk: $out"
out=$(run scraper "ipcs -m | awk '\$1 ~ /^0x/' | wc -l" 2>&1)
row "System V shared memory, from a routed worker" 'ipcs -m' "$out segment(s)"
[ "$out" = 0 ] && ok "the host's segments are not visible inside" || bad "shm inside: $out"
python3 -c '
import ctypes, os
rt = ctypes.CDLL("librt.so.1", use_errno=True)
fd = rt.mq_open(b"/egress-proof", os.O_CREAT | os.O_RDWR, 0o600, None)
print("created" if fd >= 0 else "errno %d" % ctypes.get_errno())' >"$HOME/mq.out" 2>&1
out=$(cat "$HOME/mq.out"; ls -A /dev/mqueue 2>&1)
row "a POSIX message queue of the host, same uid (control)" 'mq_open("/egress-proof", O_CREAT); ls -A /dev/mqueue' "$out"
case "$out" in *egress-proof*) ok "the host lists it: $(echo $out)" ;; *) bad "mqueue: $out" ;; esac
out=$(run scraper 'ls -A /dev/mqueue; echo "($(ls -A /dev/mqueue | wc -l) entries)"' 2>&1)
row "POSIX message queues, from a routed worker" 'ls -A /dev/mqueue' "$out"
[ "$out" = "(0 entries)" ] && ok "a fresh /dev/mqueue: $out" || bad "mqueue inside: $out"
out=$(python3 "$HOME/unix.py" /dev/log)
row "the host's syslog socket, from the host (control)" 'python3 unix.py /dev/log' "$out"
[ "$out" = syslog ] && ok "the syslog stand-in answers on the host" || bad "host syslog: $out"
out=$(run scraper "python3 $HOME/unix.py /dev/log" 2>&1)
row "the host's syslog socket, from a routed worker" 'python3 unix.py /dev/log' "$out"
[ "$out" != syslog ] && ok "/dev/log is masked: $out" || bad "syslog: $out"
mkdir -p /tmp/egress-cwd
out=$(cd /tmp/egress-cwd && run scraper 'echo STARTED' 2>&1)
code=$?
row "a working folder under a mask" "cd /tmp/egress-cwd; egress-run ... -- 'echo STARTED'" "exit $code: $out"
[ $code = 78 ] && ! grep -q STARTED <<<"$out" && ok "refused, exit 78: $out" || bad "cwd under a mask: exit $code: $out"

echo "== signals, the signal mask and ignored signals"
cat >"$HOME/blocked.py" <<'PY'
# Starts the launcher with SIGUSR1 blocked, as a parent that blocks it would.
import os, signal, sys
signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGUSR1})
os.execvp(sys.argv[1], sys.argv[1:])
PY
# dash, Debian's sh, empties its own mask as it starts, under Compose as here; bash keeps it.
# The launcher runs `sh` from PATH as Compose does, so a bash named `sh` shows what it handed on.
mkdir -p "$HOME/bashsh"
ln -sf /bin/bash "$HOME/bashsh/sh"
mask='grep SigBlk /proc/self/status'
for worker in plain scraper; do
  out=$(PATH=$HOME/bashsh:$PATH III_WORKER_NAME=$worker python3 "$HOME/blocked.py" "$bin" egress-run --assignments "$file" -- "$mask" 2>&1)
  # SIGUSR1 is signal 10: bit 9, 0x200.
  case "$out" in *SigBlk:*[2367abef]??) ok "$worker keeps the blocked SIGUSR1 it was started with: $out" ;; *) bad "$worker mask: $out" ;; esac
done
# A background job of a non-interactive shell starts with SIGINT and SIGQUIT ignored, which the
# launcher keeps in the worker as an exec would; these launchers start with both at their
# defaults, as Compose starts them.
cat >"$HOME/defaults.py" <<'PY'
import os, signal, sys
for sig in (signal.SIGINT, signal.SIGQUIT):
    signal.signal(sig, signal.SIG_DFL)
os.execvp(sys.argv[1], sys.argv[1:])
PY
for sig in HUP QUIT; do
  III_WORKER_NAME=scraper python3 "$HOME/defaults.py" "$bin" egress-run --assignments "$file" -- \
    "trap 'echo got-$sig; exit 3' $sig; echo started; i=0; while [ \$i -lt 50 ]; do sleep 0.1; i=\$((i+1)); done; exit 9" \
    >"$HOME/sig.out" 2>&1 &
  launcher=$!
  for _ in $(seq 100); do grep -q started "$HOME/sig.out" && break; sleep 0.1; done
  kill -$sig $launcher
  wait $launcher
  code=$?
  [ $code = 3 ] && grep -q "got-$sig" "$HOME/sig.out" && ok "SIG$sig to the launcher reaches the worker, which exits on its own: exit $code" \
    || bad "SIG$sig: exit $code: $(cat "$HOME/sig.out")"
done

# A hang-up the worker survives, then a termination: each signal is passed on, not only the first.
III_WORKER_NAME=scraper "$bin" egress-run --assignments "$file" -- \
  "trap 'echo got-HUP' HUP; trap 'echo got-TERM; exit 3' TERM; echo started; i=0; while [ \$i -lt 50 ]; do sleep 0.1; i=\$((i+1)); done; exit 9" \
  >"$HOME/sig.out" 2>&1 &
launcher=$!
for _ in $(seq 100); do grep -q started "$HOME/sig.out" && break; sleep 0.1; done
kill -HUP $launcher
for _ in $(seq 50); do grep -q got-HUP "$HOME/sig.out" && break; sleep 0.1; done
kill -TERM $launcher
wait $launcher
code=$?
out=$(tr '\n' ' ' <"$HOME/sig.out")
row "SIGHUP, then SIGTERM, to a routed worker's launcher" "kill -HUP; kill -TERM (worker traps both, exits 3 on TERM)" "exit $code: $out"
[ $code = 3 ] && grep -q got-HUP "$HOME/sig.out" && grep -q got-TERM "$HOME/sig.out" \
  && ok "SIGHUP then SIGTERM: both reach the worker: exit $code" || bad "HUP then TERM: exit $code: $out"
# A launcher started as a shell's background job ignores SIGQUIT: so does its routed worker.
out=$(III_WORKER_NAME=scraper "$bin" egress-run --assignments "$file" -- 'grep SigIgn /proc/self/status' 2>&1 &
wait)
# SIGQUIT is signal 3: bit 2.
case "$out" in *SigIgn:*[4567cdef]) ok "a background launcher's ignored SIGQUIT stays ignored in the routed worker: $out" ;; *) bad "background QUIT: $out" ;; esac
# A launcher started ignoring SIGHUP (as under nohup): the worker ignores it too, routed or not.
cat >"$HOME/ignoring.py" <<'PY'
import os, signal, sys
signal.signal(signal.SIGHUP, signal.SIG_IGN)
os.execvp(sys.argv[1], sys.argv[1:])
PY
for worker in plain scraper; do
  out=$(III_WORKER_NAME=$worker python3 "$HOME/ignoring.py" "$bin" egress-run --assignments "$file" -- 'grep SigIgn /proc/self/status' 2>&1)
  # SIGHUP is signal 1: bit 0.
  case "$out" in *SigIgn:*[13579bdf]) ok "$worker ignores the SIGHUP its launcher was started ignoring: $out" ;; *) bad "$worker ignored: $out" ;; esac
done

command -v pgrep >/dev/null || bad "pgrep is missing"
leftover=$(pgrep -u "$(id -u)" -f 'egress-run|sleep' || true)
[ -z "$leftover" ] && ok "nothing left running" || bad "left running: $leftover"

echo
echo "== escapes table"
{
  printf 'CASE\tCOMMAND\tRESULT\n'
  cat "$table"
} | awk -F'\t' '{ printf "| %-52s | %-80s | %s\n", $1, $2, $3 }'
echo
[ $failed = 0 ] && echo "PASS" || echo "FAILED"
exit $failed
