# tailscale

Tailscale as an iii worker. It drives the `tailscale` CLI on the Console host and exposes the whole client surface as typed `tailscale::*` functions: connectivity and peers, exit nodes and preferences, publishing local services or the Console to the tailnet with [Serve](https://tailscale.com/kb/1312/serve) or to the internet with [Funnel](https://tailscale.com/kb/1223/funnel), Taildrop file transfer, HTTPS certificates, Taildrive, accounts, tailnet lock, and updates. Through Tailscale's [admin API](https://tailscale.com/api) it also administers the whole tailnet: devices, auth keys, the access policy, DNS, users and settings. Every result is structured with keys and secrets stripped, every change to the network is approval-gated, and a **Tailscale** page in the Console puts the everyday actions one click away with QR codes for links.

## Install

```bash
iii call compose::add worker=tailscale
```

`iii call compose::add` declares the worker in `worker-compose.yaml` and starts it as part of the Compose project. The host needs [Tailscale](https://tailscale.com/download) installed; most functions also need the node signed in (`tailscale::login` returns the sign-in URL, `tailscale::connect` brings it up). Publishing needs MagicDNS and HTTPS certificates enabled for the tailnet; Funnel additionally needs a one-time tailnet-admin approval.

## Quickstart

Open **Tailscale** from the Console navigation or press `⌘K` and run `Open Tailscale`. The page shows the connection, the devices on your tailnet, network diagnostics, preferences, Taildrop, and publishing; its `⌘K` rows refresh, create a link, copy it, open it, and stop the route.

From a function call, ask the node what it sees:

```bash
iii call tailscale::status
iii call tailscale::peers::list online_only=true
iii call tailscale::ping target=phone count=3
```

```json
{
  "target": "phone",
  "direct": true,
  "replies": [
    { "via": "derp", "latency_ms": 41.2, "line": "pong from phone (100.64.0.2) via DERP(nyc) in 41.2ms" },
    { "via": "direct", "latency_ms": 3.4, "line": "pong from phone (100.64.0.2) via 192.0.2.7:41641 in 3.4ms" }
  ],
  "raw": "…"
}
```

Publish the Console to your own devices, then send a file to your phone:

```bash
iii call tailscale::share mode=serve https_port=443 path=/
iii call tailscale::file::send --json '{"paths":["/Users/me/report.pdf"],"target":"phone"}'
```

`tailscale::share` returns the HTTPS link and its QR code; `mode=funnel` publishes to the internet and needs `allow_funnel: true` in the configuration plus `confirm_public: true` on the request. `tailscale::serve::add` publishes any local port, loopback URL, or directory the same way. Stopping a Funnel route (`share::stop` / `serve::remove` with `mode=funnel`) removes public access and keeps the tailnet route, and is refused while the port serves other paths publicly (Funnel is per port); `mode=serve` removes the route. `serve::reset` with `confirm=true` removes only the routes the worker published.

The full catalogue lives in [`skills/SKILL.md`](https://github.com/iii-hq/workers/blob/main/tailscale/skills/SKILL.md) and in `iii call engine::workers::info name=tailscale`.

## Configuration

Settings live in the `configuration` worker under the id `tailscale`; edit them in the Console's global Settings modal and the worker reloads without a restart. An optional `--config <file>` YAML seed is used only when the entry is first created.

```yaml
tailscale_binary: tailscale          # CLI name or absolute path
console_url: ""                      # loopback Console root that tailscale::share publishes; empty asks this project's ADE
default_https_port: 0                # port used when a publish request omits one; 0: the request must name it
node_guard: null                     # unset: nothing guarded; set ({ports, allow}): only what it names (see "Guarding the node")
allow_funnel: false                  # operator lock for public Funnel routes
command_timeout_ms: 20000            # per CLI invocation
```

## Tailnet admin API

The `devices::*`, `keys::*`, `policy::*`, `dns::config::*`, `users::*`, `tailnet::settings::*` and `api::*` functions call `https://api.tailscale.com/api/v2` instead of the CLI, so they need a credential, never stored in the configuration as a value. The worker takes the first that applies:

1. `auth::get_token` with `{ "provider": "tailscale" }` (`api.auth_provider`), when a worker serves it (the worker checks `engine::functions::list` first, so an engine without one logs nothing). It answers `{ "access_token": "...", "expires_at": <unix seconds> }`, or `{ "api_key": "..." }`. This keeps the OAuth client in the vault and gives the worker only short-lived tokens.
2. An [OAuth client](https://tailscale.com/kb/1215/oauth-clients): `api.oauth_client_id` with `api.oauth_client_secret: secret://NAME` (or `env://NAME`), resolved through the [`secrets`](../secrets) worker, which must list `tailscale` among the secret's consumers. The worker exchanges it for an access token at `/api/v2/oauth/token`.
3. Only when no OAuth client is configured, an [API access token](https://tailscale.com/kb/1101/api): `api.api_key: secret://NAME`. These expire after 1 to 90 days, so an OAuth client is the better choice. A configured OAuth client whose secret cannot be resolved is an error, not a reason to use the API key.

```yaml
api:
  base_url: https://api.tailscale.com
  tailnet: "-"                        # the credential's tailnet
  auth_provider: tailscale            # empty skips auth::get_token
  oauth_client_id: ""
  oauth_client_secret: ""             # secret://TS_OAUTH_CLIENT_SECRET
  oauth_scopes: ""                    # empty takes everything the client was granted
  api_key: ""                         # secret://TS_API_KEY
  timeout_ms: 20000
  policy_required_tests: []           # tests every saved policy must also pass
  body_secrets: []                    # secret://NAME api::call may put into a body
```

The token is kept in memory until a minute before it expires and renewed once when the API refuses it. `base_url` takes only `https://api.tailscale.com`, since the token and the client secret go there; a loopback stand-in (for tests) also needs `III_TAILSCALE_API_LOOPBACK=1` in the worker's environment, which the settings cannot set; requests never follow a redirect and never leave it.

Give the OAuth client only the scopes for what it should do: `devices:core`, `devices:routes`, `auth_keys`, `policy_file`, `dns`, `users` and `feature_settings`, and their `:read` forms. To set tags, the client must own them in the policy's `tagOwners`.

**Access policy.** `policy::set` takes the etag from `policy::get` and refuses when the policy changed since; validates the new policy with its own tests plus `api.policy_required_tests` and saves nothing when one fails; and keeps the version it replaces in a [`state`](../state) scope it claims at start (`state::claim-namespace`, which takes it out of the public `state::*` functions; a record found there before the claim is dropped), saving nothing when it cannot. After a timeout or a 5xx the save may have landed, so the kept version stays. `policy::rollback` restores it by the `rollback_id` `set` returned, validating it like any save, and only on the tailnet that kept it, even with `force`: the tailnet named in `api.tailnet`, or with `-` the tailnet whose devices the credentials list (so `policy::set` with `-` needs `devices:core:read`, and saves nothing without it). Warnings alone (`"warning(s) found"`) do not stop a save. The claim's own accessors (`tailscale::state::*`) do not check their caller, so a program on the engine could still write there; the worker's permissions deny `tailscale::state::*` to agents. Use the required tests so a policy can never take away your own access, for example:

```yaml
policy_required_tests:
  - src: you@example.com
    accept: ["tag:server:22", "tag:server:443"]
```

**Credentials never pass through a function.** Answers have every key, token and secret withheld (`"[withheld]"`). `keys::create` stores a new auth key or OAuth client secret in `secrets` under the name given in `store_as`, created only if the name is free (checked before the key is minted), and returns `secret://NAME`. `api::call` refuses, before sending, a body that carries a credential as a value. A credential field may name `secret://NAME` only when `api.body_secrets` lists it, and never the worker's own OAuth client or API key. A secret listed there can still be sent wherever the call points it (a log-streaming endpoint takes any URL), so list only what callers may use that way. `store_secret_as` is accepted only by calls that create a credential. Calls that mint a credential (keys, webhooks, rotations, OAuth apps, new tailnets) need `store_secret_as`.

## Egress routes

An egress route sends the traffic of the programs pointed at it out through a chosen exit node, without touching the host's own Tailscale: a site that must see one address (home, an office) gets it, and nothing else on the host changes. Each route runs a userspace `tailscaled` of its own (its own node on the tailnet, its state under `egress.state_dir`, no TUN device, no root) with the route's exit node fixed, and serves a SOCKS5 proxy on loopback.

```yaml
egress:
  tailscaled_binary: tailscaled       # the daemon, run once per route
  state_dir: ""                       # empty: $III_COMPOSE_DIR/data/tailscale-egress
  check_seconds: 5                    # how often each route's daemon is read
  check_url: https://api.ipify.org    # answers with the caller's public address, for egress::verify
  routes:
    home:
      exit_nodes: [home-router]       # by host name, MagicDNS name or Tailscale IP, in order; a name two peers share names neither
      on_down: fail-closed            # or fail-over: the next online node, back after switch_back_minutes
      switch_back_minutes: 10
      socks5_port: 1055               # the route's proxy: socks5h://127.0.0.1:1055
      http_port: 0                    # an HTTP proxy as well, behind the same gate; 0: none
      wireguard_port: 0               # the daemon's UDP port for WireGuard, on every interface; 0: the system picks
      probe_seconds: 0                # fetch check_url through the route this often; 0: off
      probe_failures: 2               # failed probes in a row before the exit node counts as down
      auth_key: secret://HOME_EGRESS_AUTH_KEY   # used once, when the route's node first joins
      hostname: ""                    # empty: iii-egress-<route>
      expect_addresses: []            # addresses egress::verify must see; empty: the exit node's public endpoints
```

A program sends its traffic through the `proxy` that `tailscale::egress::status` returns (`socks5h`: the route's node resolves names, through the exit node when it offers DNS, else with this host's resolver; the traffic itself always leaves at the exit node). Before a burst of calls it asks `status` or `verify` and stops when `up` is false; `reason` says why.

**Proving the exit address.** `tailscale::egress::verify` fetches `check_url` through the route and holds the address the page saw against what proves the route leaves at its exit node. With `expect_addresses` set, the address must be one of them (`expected_by: "list"`). With it empty, the address must be one of the exit node's public endpoints as the route's own node sees them (`expected_by: "tailnet"`): the worker asks the route's daemon (`tailscale status --json` on its socket) for the peer in use as exit node, takes its `CurAddr` and `Addrs` without their ports, and drops every address that is not global (private, loopback, link-local, Tailscale's CGNAT and unique-local ranges, documentation and the like). An empty list never passes on its own: when the tailnet shows no public endpoint for the exit node (it is reached only through a relay, or sits behind a NAT that hides its address), `ok` is false, `expected_by` is null and `reason` says the address cannot be proven; set `expect_addresses` for such a route. A mismatch is `ok: false` too, naming the seen address and the expected ones.

```json
{"ok": false, "route": "home", "address_seen": "203.0.113.9", "exit_node": "home-router", "expected_by": "list", "reason": "`203.0.113.9` is not one of the addresses this route expects (203.0.113.7)"}
```

**It fails closed.** The route's port is the worker's gate, not the daemon's: it forwards a connection to the daemon's own proxy only while the route is up (its node signed in, its exit node in use and online) and refuses it otherwise. A daemon that has just started, before its exit node takes effect, is never reachable through it, and with `fail-closed` the exit node never changes: while it is down, traffic through the route fails and nothing leaves directly. When the route goes down, connections the gate already forwarded are cut too. Besides reading each daemon every `check_seconds`, the worker follows each daemon's IPN bus and closes the gate as soon as its node stops running, its exit node changes, or the exit node stops offering its routes, rather than at the next pass. A node that stops running clears its routes, after which the daemon's proxy would dial directly; tailscaled reports that just before it reconfigures, so what is left open is the time the report takes to reach the worker, around a millisecond. (While an exit node is set, tailscaled drops what it cannot send through it rather than sending it directly.) The route daemons need `tailscaled` 1.102 or later for the bus to report peer changes; older ones still close the gate on the state and exit-node changes. Changing a route's node by hand takes its socket, in a folder only the worker's user can open. Only a later pass that reads the daemon again reopens the gate, and not while the worker cannot follow the bus. An open gate holds for a lease each pass renews (a minute plus four `check_seconds`, plus a minute per route), so if passes stop, it closes by itself. `fail-over` moves to the next online node in `exit_nodes` and back once an earlier one has been online for `switch_back_minutes`.

**Its ports are the worker's.** The worker binds a route's `socks5_port` (and `http_port`, when set) as soon as the route is in its settings, before its node has joined or its key is there, and refuses every connection on them until the route is up. A program pointed at the route's proxy therefore reaches this worker's gate, never another local process that took the port first. `egress::status` says so in `listening`: `socks` (and `http`, `null` when the route has no HTTP proxy) is true only while the worker holds that port and accepts on it. A port that another process holds keeps the route from ever opening: no daemon starts, `reason` says `port <n> is held by another process`, and every pass tries again. A route that is removed, or whose ports change, lets go of its old ports.

An exit node can look online and pass no traffic. With `probe_seconds` on, the worker fetches `check_url` through the route's daemon on that interval, and after `probe_failures` failures in a row the node in use counts as down for `switch_back_minutes` (fail-over moves on; fail-closed stays down). The route is then up only once a probe through its exit node has passed, after every start and every switch.

`tailscale::egress::on-changed` is called with the route's state on every change, and `cause` says why: `started`, `exit-node-down`, `exit-node-back`, `switched-over`, `switched-back`, `probe-failed`, `by-hand`, or `outside` (the route's daemon was pointed at another exit node by something else; the worker puts its own choice back). `tailscale::egress::use` sends a route through one of its exit nodes by hand for `hold_minutes`, and `exit_node: null` hands it back.

Each machine runs its own `tailscale` worker for its own routes, since a route's proxy listens on that machine's loopback. Several machines on one engine keep apart by engine namespace: share a machine's worker through [`mesh`](../mesh), or start it with `III_NAMESPACE` and `III_CONFIG_NAME` set, and call `tailscale::egress::*` in that namespace. Besides its proxies on loopback, each route's daemon listens on a UDP port for WireGuard, on every interface, as any Tailscale node does: `wireguard_port`, or one the system picks when that is 0. Set it, and a firewall or a check of the machine's listening ports can tell the daemon's port from anything else. `egress::status` says whether a route's daemon runs (`daemon`): a route whose node has never joined and has no key runs none.

The route's node needs an [auth key](https://tailscale.com/kb/1085/auth-keys) (`keys::create` makes one and stores it as `secret://NAME`; give the route's node a tag of its own), and the tailnet policy must let that tag use exit nodes (a grant to `autogroup:internet`). The key goes to the CLI as a file readable by this user only, removed straight after, and is used once: the node keeps its identity in its state folder. A route whose node has never joined starts no daemon until its key resolves (its ports are held all the same, and refuse); it looks for the key once a minute and logs only when the reason changes.

### Routing other workers

Where any worker's traffic leaves is a setting of this worker, enforced around that worker rather than trusted to it. `egress.assignments` names, per worker (its Compose container key, `III_WORKER_NAME`), the route its traffic leaves through and what happens while that route is down; `egress.unroutable` lists the workers that must never be routed, each with why.

```yaml
egress:
  routes:
    home:
      exit_nodes: [home-router]
      socks5_port: 1055
      http_port: 1056                 # a routed worker needs it: most runtimes take only an HTTP proxy
      direct_socks5_port: 1057        # the fallback gates, for workers with on_down: direct
      direct_http_port: 1058
  assignments:
    scraper: { route: home, on_down: fail }    # fail (default): nothing leaves while home is down
    fetcher: { route: home, on_down: direct }  # direct: straight from the host while home is down
  unroutable:
    http: serves the host's loopback for other workers
```

`tailscale::egress::assignments::list` shows each assignment with whether its route exists and its state (`up`, `down`, `starting`), and the unroutable workers; a worker it does not list leaves straight from the host. `assignments::set` and `assignments::remove` change the setting (`set` gives a route its fallback gates' ports the first time a worker uses it with `direct`). The setting refuses, and nothing is saved: an assignment for this worker (it serves the routes), for a worker listed in `unroutable`, or naming a route that does not exist or has no `http_port`. `routes::remove` refuses a route a worker is assigned to, naming the workers.

**The launcher.** The worker writes `egress-assignments.json` into its state folder (`$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`; `$III_TAILSCALE_EGRESS_ASSIGNMENTS` names another file) whenever its settings load or change, in one step and readable by its user only. It holds each route's gate ports, the fallback gate ports of routes used with `direct`, the assignments, and `written_at`. Then it asks Compose to restart (`compose::restart`) each worker whose way out changed, so it starts again inside or outside its route; a restart that fails is logged, and that worker keeps its old way out until it restarts. A Compose file wraps each worker's run line as `workers/tailscale/tailscale egress-run -- <original command>`, and the launcher, started with the worker's environment, reads the file:

- **No assignment** (no `III_WORKER_NAME`, no file, the worker not in it): the command replaces the launcher (`exec`), so its pid, command line and process tree are exactly what they would be without it. A single argument is a shell line, run with `/bin/sh -c` as Compose runs one; several are a program and its arguments, run as given.
- **Assigned, but its route is not in the file** (or the file cannot be read): it prints ``egress route `X` does not exist; refusing to start <worker> unrouted`` and exits 78 at once. It never starts an assigned worker unrouted. The `tailscale` worker itself is never routed and always starts.
- **Assigned:** the command runs in a new user and network namespace (`unshare --user --map-root-user --net --kill-child`), whose only network is its own loopback. On it, at the same port numbers as on the host, the launcher serves the engine's port (from `III_URL`, which must be on `127.0.0.1`) and the route's two gates, and passes each connection across to the host's port through a unix socket in a private folder. `III_URL` and the proxy addresses are the same inside as outside. The command gets `ALL_PROXY=socks5h://127.0.0.1:<socks5>`, `HTTP_PROXY` and `HTTPS_PROXY=http://127.0.0.1:<http>` (lower-case too), `NO_PROXY=127.0.0.1,localhost` so the engine stays direct, and `NODE_USE_ENV_PROXY=1` for Node's own `fetch`. SIGTERM and SIGINT to the launcher reach the command, and the launcher exits as the command did (its code, or 128 plus the signal). It exits 70 when the namespace cannot be made, and 126 or 127 when the command cannot be run.

**What that guarantees.** A routed worker can reach only the engine and its route's proxies. Nothing else on the host's loopback, no other address, and no name server: names resolve only through the proxies (`socks5h`, or the HTTP proxy's `CONNECT`). A library that ignores the proxy variables fails rather than leaks. With `on_down: fail` its proxies are the route's own gates, which refuse while the route is down. With `on_down: direct` they are the route's fallback gates, which forward to the route's daemon while the route is up, exactly as its own gates do, and while it is down act as a plain proxy that dials straight from the host (SOCKS5 `CONNECT` with names resolved on the host, HTTP `CONNECT`, and plain HTTP). The route's own gates stay fail-closed either way. The fallback gates take their ports as soon as the route has both set, and refuse every connection while no worker uses the route with `direct`.

**What cannot be routed.** An engine's in-process workers have no command of their own to start. A worker that serves a port on the host's loopback for others cannot be routed either, since a routed worker's listeners are inside its namespace, where nothing outside reaches them. List them in `unroutable`.

The launcher needs Linux with unprivileged user namespaces (`kernel.unprivileged_userns_clone`, and no seccomp or AppArmor profile that refuses them) and util-linux `unshare` on `PATH`; it brings the namespace's loopback up itself, with no `ip` binary. Elsewhere, an assigned worker refuses to start. `tests/egress-run-namespace.sh` proves it in a Linux container with Docker.

### Guarding the node the worker runs on

The worker drives the node of the machine it runs on, so on a machine whose own services depend on that node (the routes it publishes with `tailscale serve`, the tailnet it is reached over, its files), set `node_guard`. Set, it is an allow-list, and everything it does not name is refused: `ports` lists the serve ports the worker may publish on, change or remove (a port the machine gains later is refused until someone adds it), and `allow` lists the node-wide changes it may make. Those are `reset`, `funnel`, `exit-node`, `shields`, `prefs` (every preference, host name and auto-update included), `logout`, `login` (and `connect`, which signs a node in that needs it), `down`, `account-switch`, `update`, `this-device`, `cert`, `file-send`, `file-receive`, `drive` and `bugreport`. Without `this-device` the worker refuses admin-API writes to this node's own device, through `devices::*` or `api::call`, suspending or deleting the user who owns it, turning HTTPS certificates or MagicDNS off for the tailnet (which takes every serve route down), and any `api::call` write to the tailnet itself, its settings, DNS, services or device attributes; settings and DNS go through `tailnet::settings::set` or `dns::config::set`, which check them. `cert`, `file-send`, `file-receive` and `drive`, when allowed, read and write only in `files/` under the worker's data folder (`$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`). The guard holds for every caller (agents, other workers, the Console page), not only for agents' approvals, and a refused call answers `refused: …` before the CLI runs or the admin API is called. `this-device` reads which node this is from the local client, and refuses when it cannot tell. The guard does not judge what an access policy says: a policy that takes this node's Funnel attribute or its access away is stopped only by `api.policy_required_tests`.

A guard is a setting, and settings change at runtime. A machine that must never run the worker unguarded sets `III_TAILSCALE_NODE_GUARD=required` in the worker's environment, where no caller of `configuration::set` reaches. Then a missing guard allows nothing, and the guard the worker started with holds until it restarts, with what it rests on: `default_https_port`, `allow_funnel`, the programs it runs (`tailscale_binary`, `egress.tailscaled_binary`), the folder its routes write in (`egress.state_dir`), `api.policy_required_tests` and `api.body_secrets`. Later changes to those wait for the restart. Keys the guard does not know are ignored, since in an allow-list they can only fail to grant: an old `protected_ports`/`refuse` guard, or one merged under a new one, allows only what `ports` and `allow` name. A `node_guard` the worker cannot read at all (an unknown action, a list) allows nothing, if the configuration service lets it through at all. `tailscale::configuration` reports the guard in force, whether it is required, and the CLI and `tailscaled` the worker runs. For a server reached over its tailnet, publishing nothing through the worker:

```yaml
node_guard:
  ports: []
  allow: []
```

`serve::reset` removes only the routes this worker published (kept in `published.json` in the worker's data folder), never routes other software made, and none on a port the guard does not name; it names any it could not remove. Funnel is per port: publishing with it makes every route on the port public, and publishing without it makes them all tailnet-only. So a port keeps one mode: a publish is refused when the port serves another path the other way. `serve::reset` leaves a route alone that other software has put in place of one the worker published, and says when a port stays public because other software added routes to it since.

## Run from source with compose

Workers in this repository run locally through [`iii compose`](https://github.com/iii-hq/workers/blob/main/harness/DEVELOPMENT.md). Add a container after the ADE worker:

```yaml
containers:
  tailscale:
    worker: path://../tailscale
    start_after:
      - ade
    environment:
      RUST_LOG: info
    scripts:
      run: cargo run --locked --bin tailscale
```

The first build runs `pnpm install && pnpm build` inside `ui/` (Node 22 on PATH); set `SKIP_UI_BUILD=1` to reuse an existing `ui/dist`. `III_TAILSCALE_UI_WATCH=1` hot-reloads the page from `ui/dist` into open Console tabs while `pnpm --dir ui watch` runs.

## Security

- Read-only functions (status, peers, netcheck, ping, whois, DNS, preferences, route list, Taildrop targets, lock status, accounts, metrics) are allowed for agents by default. Connect, login, logout, publishing, route removal, preference changes, exit node, Taildrop, Taildrive, certificates, account switch, and update need approval.
- Serve routes are reachable only by devices your tailnet policy admits and carry `Tailscale-User-Login` / `Tailscale-User-Name` headers. Funnel routes are public and carry no identity headers; both locks (`allow_funnel` and `confirm_public`) are required and the page confirms before publishing.
- `serve::add` targets must be a local port, a loopback URL, or an absolute path; the Console target for `share` must be a loopback URL pointing at the Console root.
- Responses never include node keys, private keys, or login secrets, nor capability maps beyond the one capability `whois` is asked for; `tailscale debug prefs` is read for preferences and its `Config` block is dropped.
- Admin API reads (`devices::list`, `get`, `routes::list`, `keys::list`, `get`, `policy::get`, `validate`, `preview`, `dns::config::get`, `users::list`, `get`, `tailnet::settings::get`) are allowed for agents by default. `api::get` reads any admin API path (audit logs, invites and the like), so it needs approval, as does every admin API change, `api::call` included; `api::call` never saves the access policy (that is `policy::set`, with its validation and rollback). A credential `api::call` or `keys::create` mints is stored for the `consumers` the caller names, so approving the call approves who may read it. Changing the policy, a device's tags or routes, users or DNS can cut devices off, including the one you are on; the admin console stays reachable over the internet to undo it.
- `egress::status`, `egress::verify`, `egress::routes::list` and `egress::assignments::list` are allowed for agents; `assignments::set` and `::remove` restart a worker and change where its traffic goes, so they need approval. Routes are settings, so only whoever may change the worker's settings adds one. Each route's daemon listens on its own loopback port, behind the route's gate, which local processes could reach directly.
