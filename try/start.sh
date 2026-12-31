#!/usr/bin/env bash
# Starts this branch: its own iii engine, its own data, made-up chats, a made-up model.
#
#   try/start.sh             build (the first time), start, then open http://127.0.0.1:18113
#   try/start.sh stop        stop everything it started
#   try/start.sh delete      stop it and delete its folder .try/ (data, programs, downloads)
#   try/start.sh build       only build
#
# Everything it makes is in .try/ beside this folder. It runs in an empty environment with a home
# folder of its own, so it finds no logins, keys or addresses of yours, and listens on 127.0.0.1 only.
# TRY_PORT (18113), TRY_ENGINE_PORT (18134) and TRY_MODEL_PORT (18180) change the ports.
# TRY_MORE="browser acp-client" adds workers of this repository to the ones that run. voice needs cmake and Vulkan's
# headers to build.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; D=$ROOT/.try

# Start again with nothing from the shell but the way to the tools and our own settings.
if [ "${TRY_CLEAN:-}" != "$ROOT" ]; then
  H=$D/home
  exec env -i TRY_CLEAN="$ROOT" PATH="$PATH" HOME="$H" USER=try LANG=C.UTF-8 TERM="${TERM:-dumb}" TMPDIR="$D/tmp" \
    XDG_CONFIG_HOME="$H/.config" XDG_DATA_HOME="$H/.local/share" XDG_STATE_HOME="$H/.local/state" XDG_CACHE_HOME="$H/.cache" XDG_RUNTIME_DIR="$D/tmp" \
    CARGO_HOME="$D/cargo" RUSTUP_HOME="$D/rustup" COREPACK_HOME="$D/corepack" npm_config_store_dir="$D/pnpm" npm_config_cache="$D/npm" COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0 GIT_ASKPASS=true SSH_AUTH_SOCK= GH_TOKEN= GITHUB_TOKEN= \
    III_TELEMETRY_ENABLED=false DO_NOT_TRACK=1 \
    TRY_PORT="${TRY_PORT:-18113}" TRY_ENGINE_PORT="${TRY_ENGINE_PORT:-18134}" TRY_MODEL_PORT="${TRY_MODEL_PORT:-18180}" \
    TRY_RELEASED="${TRY_RELEASED:-}" TRY_WORKERS="${TRY_WORKERS:-}" TRY_MORE="${TRY_MORE:-}" TRY_CONTAINER="${TRY_CONTAINER:-}" \
    bash "$ROOT/try/start.sh" "$@"
fi

IIIV=0.28.1
WORKERS=${TRY_WORKERS:-"state queue database session-manager llm-router provider-llamacpp context-manager iii-directory cron approval-gate ide github kanban writing usage ade"}
WORKERS="$WORKERS $TRY_MORE harness"
HOST=127.0.0.1
# In a container the page has to be reachable from outside it; the container publishes it on 127.0.0.1 only.
if [ -n "$TRY_CONTAINER" ] && { [ -f /.dockerenv ] || [ -f /run/.containerenv ]; }; then HOST=0.0.0.0; fi

say() { printf '\n== %s\n' "$*"; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "Please install $1 first: $2"; exit 1; }; }
# Ours only if the number still belongs to a process that runs from this folder.
alive() { [ -f "$D/$1.pid" ] && ps -o args= -p "$(cat "$D/$1.pid")" 2>/dev/null | grep -qF "$ROOT/"; }
stop() {
  local p i
  for p in compose model; do
    if alive "$p"; then
      kill -INT "$(cat "$D/$p.pid")" 2>/dev/null || true
      for i in $(seq 1 40); do alive "$p" || break; sleep 0.5; done
      if alive "$p"; then kill -TERM "$(cat "$D/$p.pid")" 2>/dev/null || true; sleep 1; fi
    fi
    rm -f "$D/$p.pid"
  done
}
answers() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }
ports() {
  local p
  for p in "$TRY_ENGINE_PORT" "$TRY_PORT" "$TRY_MODEL_PORT"; do
    case $p in 49134|3113) echo "Port $p is iii's usual one, so it could be your own iii. Please take another."; exit 1 ;; esac
    if answers "$p"; then echo "Something already answers on port $p. Nothing was started. Set TRY_PORT, TRY_ENGINE_PORT or TRY_MODEL_PORT."; exit 1; fi
  done
}
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
engine() {
  local t s
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)         t=x86_64-unknown-linux-gnu;  s=d42a103c111e875453bb6c508bd380f0bddf5ca6b0dfbe7ef5c143b2d2b1b4e8 ;;
    Linux-aarch64)        t=aarch64-unknown-linux-gnu; s=fa8cda23182f6fc6ff44e7692946d4091108adcb1f6fa27175fdec7a816f1461 ;;
    Darwin-arm64)         t=aarch64-apple-darwin;      s=0ae3545e9ba62f27ba17140e80a0fcbc9b487250ab4adeb812201838982e0edb ;;
    Darwin-x86_64)        t=x86_64-apple-darwin;       s=b8cb4a5336af0f4141a631e3593640911695959d8d2f0220569cea5e52b1aac4 ;;
    *) echo "There is no iii engine for $(uname -s) $(uname -m) in this script."; exit 1 ;;
  esac
  [ "$(cat "$D/engine" 2>/dev/null)" != "$s" ] || return 0
  say "Getting iii's engine $IIIV"
  curl -fsSL --retry 3 -o "$D/tmp/iii.tar.gz" "https://github.com/iii-hq/iii/releases/download/iii/v$IIIV/iii-$t.tar.gz"
  [ "$(sha "$D/tmp/iii.tar.gz")" = "$s" ] || { echo "The download isn't the file that was expected. Nothing was started."; rm -f "$D/tmp/iii.tar.gz"; exit 1; }
  rm -rf "$D/tmp/iii"; mkdir -p "$D/tmp/iii"; tar -xzf "$D/tmp/iii.tar.gz" -C "$D/tmp/iii"
  install -m 755 "$(find "$D/tmp/iii" -type f -name iii | head -1)" "$D/bin/iii"; rm -rf "$D/tmp/iii" "$D/tmp/iii.tar.gz"
  echo "$s" > "$D/engine"
}
build() {
  local w p head t0=$SECONDS
  need git "https://git-scm.com"; need node "https://nodejs.org, 22 or newer"
  head=$(git rev-parse HEAD 2>/dev/null || echo none)
  if [ "$(cat "$D/built" 2>/dev/null)" = "$head $WORKERS" ]; then
    # A new container has the volume, but not the page that was built beside it.
    [ -f ade/web/dist/index.html ] || { mkdir -p ade/web/dist; cp -R "$D/page/." ade/web/dist/; }
    return 0
  fi
  need corepack "npm install -g corepack"; need rustup "https://rustup.rs"
  local pnpm="corepack pnpm@11.13.1"
  say "1 of 3: packages"; $pnpm install --frozen-lockfile --ignore-scripts
  say "2 of 3: pages"
  (cd ade/web && node scripts/generate-vendor-shims.mjs && $pnpm exec vite build)
  rm -rf "$D/page"; cp -R ade/web/dist "$D/page"
  for w in $WORKERS; do for p in "$w/ui" "$w/native-ui" "$w/cursor"; do [ ! -f "$p/package.json" ] || $pnpm --dir "$p" build; done; done
  say "3 of 3: programs. This is the long part, and only the first time."
  export CARGO_TARGET_DIR="$D/target" CARGO_PROFILE_DEV_DEBUG=0 SKIP_UI_BUILD=1 SKIP_WEB_BUILD=1
  for w in $WORKERS; do
    echo "-- $w ($(( (SECONDS - t0) / 60 )) min so far)"
    (cd "$w" && cargo build --locked --bin "$w"); cp "$CARGO_TARGET_DIR/debug/$w" "$D/bin/"
  done
  echo "$head $WORKERS" > "$D/built"; echo "Built in $(( (SECONDS - t0) / 60 )) minutes."
}
compose_file() {
  local w
  printf 'namespace: try-everything\nstartup_timeout: 5m\nstop_timeout: 10s\nengine:\n  url: ws://127.0.0.1:%s\ncontainers:\n' "$TRY_ENGINE_PORT"
  for w in $WORKERS; do
    if [ -n "$TRY_RELEASED" ]; then printf '  %s:\n    worker: package://%s\n    version: "*"\n' "$w" "$w"
    else printf '  %s:\n    worker: path://%s\n    scripts:\n      run: %s\n' "$w" "$ROOT/$w" "$D/bin/$w"; fi
    printf '    environment:\n      RUST_LOG: info\n      III_TELEMETRY_ENABLED: "false"\n'
    case $w in
      ade) printf '      III_CLOUD_URL: http://127.0.0.1:1\n    config_override:\n      http_host: %s\n      http_port: %s\n' "$HOST" "$TRY_PORT" ;;
      # iii's normal mode: whatever changes something asks first.
      approval-gate) printf '    config_override:\n      default_mode: manual\n' ;;
      # By itself it would fetch a search model (180 MB, Hugging Face) and skills from iii's registry. The search works without.
      iii-directory) printf '    config_override:\n      auto_download: false\n      function_search_model_download: false\n' ;;
      # An empty address: without it the router downloads iii's list of models from GitHub every hour.
      llm-router) printf '    config_override:\n      settings:\n        model_manifest_url: ""\n      providers:\n        llamacpp:\n          api_url: http://127.0.0.1:%s/v1\n' "$TRY_MODEL_PORT" ;;
    esac
  done
}
start() {
  cat <<'T'
This is a preview for trying only. iii has not reviewed or merged it.
Use no real accounts or data in it. An agent with a shell can do whatever you can do on this
computer: the home folder of its own doesn't change that. A container is the safer way,
TRY-EVERYTHING.md has the line for it.
T
  if alive compose; then echo; echo "It runs already: http://127.0.0.1:$TRY_PORT (stop it with try/start.sh stop)"; exit 0; fi
  ports; engine; [ -n "$TRY_RELEASED" ] || build; compose_file > "$D/run/worker-compose.yaml"
  say "Starting"
  nohup node "$ROOT/try/model.mjs" > "$D/model.log" 2>&1 < /dev/null & echo $! > "$D/model.pid"
  # No III_URL: with it, compose looks for an engine that runs already instead of starting its own.
  (cd "$D/run" && exec nohup "$D/bin/iii" --no-update-check compose --up -f "$D/run/worker-compose.yaml" > "$D/compose.log" 2>&1 < /dev/null) & echo $! > "$D/compose.pid"
  TRY_DIR="$D" PATH="$D/bin:$PATH" node "$ROOT/try/chats.mjs" || { echo; echo "It didn't come up. The end of .try/compose.log:"; tail -25 "$D/compose.log"; stop; exit 1; }
  printf '\nReady: http://127.0.0.1:%s\nTen things to try first are in TRY-EVERYTHING.md. Stop it with try/start.sh stop.\n' "$TRY_PORT"
}
[ "$(id -u)" != 0 ] || [ "$HOST" = 0.0.0.0 ] || { echo "Please don't run this as root."; exit 1; }
case "${1:-start}" in start|build) mkdir -p "$D/bin" "$D/run" "$D/home" "$D/tmp" "$D/projects" ;; esac
case "${1:-start}" in
  start) start ;;
  build) engine; build ;;
  stop) stop; echo "Stopped." ;;
  delete)
    stop; rm -rf "$D"; echo "Stopped. The programs, the downloads, the chats and the settings are deleted (.try/)."
    [ ! -d node_modules ] || echo "Packages and built pages are still in this folder. To remove them too, delete the folder: rm -rf '$ROOT'" ;;
  *) sed -n '2,15p' "$ROOT/try/start.sh"; exit 2 ;;
esac
