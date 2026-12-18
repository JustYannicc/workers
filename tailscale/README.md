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

`authorize`, `expire`, `rename`, `tags::set`, `key-expiry::set` and `ip::set` read the device back after the change and answer `{ device, applied, refreshed, refresh_error }`. A failed change is an error. Once the change has succeeded it stands: when the read back fails, the call still succeeds with `refreshed: null` and `refresh_error` saying why (`<code>: …`), so retry only `devices::get`, never the change.

**Credentials never pass through a function.** Answers have every key, token and secret withheld (`"[withheld]"`). `keys::create` stores a new auth key or OAuth client secret in `secrets` under the name given in `store_as`, created only if the name is free (checked before the key is minted), and returns `secret://NAME`. `api::call` refuses, before sending, a body that carries a credential as a value. A credential field may name `secret://NAME` only when `api.body_secrets` lists it, and never the worker's own OAuth client or API key. A secret listed there can still be sent wherever the call points it (a log-streaming endpoint takes any URL), so list only what callers may use that way. `store_secret_as` is accepted only by calls that create a credential. Calls that mint a credential (keys, webhooks, rotations, OAuth apps, new tailnets) need `store_secret_as`.

## Egress routes

An egress route sends the traffic of the programs pointed at it out through a chosen exit node, without touching the host's own Tailscale: a site that must see one address (home, an office) gets it, and nothing else on the host changes. Each route runs a userspace `tailscaled` of its own (its own node on the tailnet, its state under `egress.state_dir`, no TUN device, no root) with the route's exit node fixed, and serves a SOCKS5 proxy on loopback.

```yaml
egress:
  tailscaled_binary: tailscaled       # the daemon, run once per route
  state_dir: ""                       # empty: $III_COMPOSE_DIR/data/tailscale-egress
  check_seconds: 5                    # how often each route's daemon is read
  check_url: https://api.ipify.org    # answers with the caller's public address, for egress::verify
  restart_timeout_seconds: 60         # how long compose::restart of a moved worker may take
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

Neither proves the exit node was used when the exit node and this machine share one public address (both behind the same router, say): the address the page sees is then the same either way. So `verify` also fetches `check_url` straight from this machine, with no proxy and the same timeout, over the same IP family as the address seen through the route (an IPv4 address is compared with this machine's IPv4 one, never its IPv6 one), and reports what it saw as `direct_address`. When the two are the same, `ok` is false whatever matched, with `reason` "the route's exit address is the same as this machine's own; the exit node cannot be told apart": prove such a route from another vantage point, or give it an exit node elsewhere. A direct fetch that fails, or that cannot be made over that family (`check_url` has no address of it), fails nothing on its own; `direct_address` is then null and `direct_note` says why.

```json
{"ok": false, "route": "home", "address_seen": "203.0.113.9", "exit_node": "home-router", "expected_by": "list", "reason": "`203.0.113.9` is not one of the addresses this route expects (203.0.113.7)", "direct_address": "198.51.100.4", "direct_note": null}
```

**It fails closed.** The route's port is the worker's gate, not the daemon's: it forwards a connection to the daemon's own proxy only while the route is up (its node signed in, its exit node in use and online) and refuses it otherwise. A daemon that has just started, before its exit node takes effect, is never reachable through it, and with `fail-closed` the exit node never changes: while it is down, traffic through the route fails and nothing leaves directly. When the route goes down, connections the gate already forwarded are cut too. Besides reading each daemon every `check_seconds`, the worker follows each daemon's IPN bus and closes the gate as soon as its node stops running, its exit node changes, or the exit node stops offering its routes, rather than at the next pass. A node that stops running clears its routes, after which the daemon's proxy would dial directly; tailscaled reports that just before it reconfigures, so what is left open is the time the report takes to reach the worker, around a millisecond. (While an exit node is set, tailscaled drops what it cannot send through it rather than sending it directly.) The route daemons need `tailscaled` 1.102 or later for the bus to report peer changes; older ones still close the gate on the state and exit-node changes. Changing a route's node by hand takes its socket, in a folder only the worker's user can open. Only a later pass that reads the daemon again reopens the gate, and not while the worker cannot follow the bus. An open gate holds for a lease each pass renews (a minute plus four `check_seconds`, plus a minute per route), so if passes stop, it closes by itself. `fail-over` moves to the next online node in `exit_nodes` and back once an earlier one has been online for `switch_back_minutes`.

**Its ports are the worker's.** The worker binds a route's `socks5_port` (and `http_port`, when set) as soon as the route is in its settings, before its node has joined or its key is there, and refuses every connection on them until the route is up. A program pointed at the route's proxy therefore reaches this worker's gate, never another local process that took the port first. `egress::status` says so in `listening`: `socks` (and `http`, `null` when the route has no HTTP proxy) is true only while the worker holds that port and accepts on it, and a route is `up` only while it holds every one of them, since routed workers send through the HTTP port as much as the SOCKS5 one. A port that another process holds keeps the route from ever opening: no daemon starts, `reason` says `port <n> is held by another process`, and every pass tries again. A route that is removed, or whose ports change, lets go of its old ports, but they are not handed to another route straight away: see below.

**Its daemons stop with the worker.** SIGTERM or SIGINT (and SIGHUP, unless the worker was started with it ignored, as `nohup` starts it) stops every route's daemon before the worker exits. A check under way is cut short; one that does not let go within a second (stuck in a call that never returns) is left behind, and the daemons are stopped by the pids the worker keeps for every daemon it started instead. Either way every daemon gets SIGTERM at once and up to 3 seconds in all, and any still running is then killed and given up to a second to go. So the routes are stopped within 5 seconds, and the worker exits within 6: it gives its engine connection up to a second to close after them, inside a supervisor's usual 10. A second SIGTERM or SIGINT kills every route daemon still running and exits at once, with 143 or 130. On Linux a daemon also dies with a worker killed outright (SIGKILL, the OOM killer), through a parent-death SIGKILL the kernel sends it; the kernel drops that request when the `tailscaled` binary is set-user-ID, set-group-ID or has file capabilities ([prctl(2)](https://man7.org/linux/man-pages/man2/prctl.2.html), `PR_SET_PDEATHSIG`), so give it none of those. Elsewhere, and for such a binary, the next worker to start a route stops a daemon left behind first.

An exit node can look online and pass no traffic. With `probe_seconds` on, the worker fetches `check_url` through the route's daemon on that interval, and after `probe_failures` failures in a row the node in use counts as down for `switch_back_minutes` (fail-over moves on; fail-closed stays down). The route is then up only once a probe through its exit node has passed, after every start and every switch.

**Events.** Both are private: only this worker calls them, and agents cannot (`iii-permissions.yaml` denies them).

`tailscale::egress::on-changed` is called with the route's state on every change, and `cause` says why: `started`, `exit-node-down`, `exit-node-back`, `switched-over`, `switched-back`, `probe-failed`, `by-hand`, or `outside` (the route's daemon was pointed at another exit node by something else; the worker puts its own choice back). `tailscale::egress::use` sends a route through one of its exit nodes by hand for `hold_minutes`, and `exit_node: null` hands it back.

Each machine runs its own `tailscale` worker for its own routes, since a route's proxy listens on that machine's loopback. Several machines on one engine keep apart by engine namespace: share a machine's worker through [`mesh`](../mesh), or start it with `III_NAMESPACE` and `III_CONFIG_NAME` set, and call `tailscale::egress::*` in that namespace. Besides its proxies on loopback, each route's daemon listens on a UDP port for WireGuard, on every interface, as any Tailscale node does: `wireguard_port`, or one the system picks when that is 0. Set it, and a firewall or a check of the machine's listening ports can tell the daemon's port from anything else. `egress::status` says whether a route's daemon runs (`daemon`): a route whose node has never joined and has no key runs none.

The route's node needs an [auth key](https://tailscale.com/kb/1085/auth-keys) (`keys::create` makes one and stores it as `secret://NAME`; give the route's node a tag of its own), and the tailnet policy must let that tag use exit nodes (a grant to `autogroup:internet`). The key goes to the CLI as a file readable by this user only, removed straight after, and is used once: the node keeps its identity in its state folder. A route whose node has never joined starts no daemon until its key resolves (its ports are held all the same, and refuse); it looks for the key once a minute and logs only when the reason changes.

### Routing other workers

Where any worker's traffic leaves is a setting of this worker, enforced around that worker rather than trusted to it. `egress.assignments` names, per worker (its Compose container key, `III_WORKER_NAME`), the route its traffic leaves through, what happens while that route is down, and the destinations it may reach straight from the host; `egress.unroutable` lists the workers that must never be routed, each with why.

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
    fetcher: { route: home, on_down: direct }  # direct: straight from the host, to public addresses only, while home is down
    reporter:
      route: home
      allow_direct: ["db.internal:5432", "10.0.0.5:22"]   # exact host:port, reached straight from the host
  unroutable:
    http: serves the host's loopback for others
```

`tailscale::egress::assignments::list` shows each assignment with whether its route exists and its state (`up`, `down`, `starting`), its `allow_direct`, why it cannot be followed (`error`), whether its restart is still pending (`restart_pending`), what its proxies carried (`traffic`), and the way out its running launcher actually applied (`running: {route, on_down, since, ports, pid, stale}`, null while no launcher runs it routed); a worker it does not list leaves straight from the host. When `running` differs from the assignment, the worker still runs the old way. `stale: true` says the launcher that wrote it is gone (its `pid` runs nothing): it was killed outright, so the entry was never cleared, and nothing runs that way now. `assignments::set` and `assignments::remove` change the setting (`set` gives a route its fallback gates' ports the first time a worker uses it with `direct`). An `allow_direct` entry allows a socket, a host and a port, not a site: everything served behind it is reachable straight from the host, every virtual host and every TLS server name included, whatever the worker puts in its `Host` header or SNI. Allow a shared front end (a reverse proxy, a CDN address) only when the worker may reach everything behind it. `set` refuses, and nothing is saved: an assignment for this worker (it serves the routes), for a worker listed in `unroutable`, naming a route that does not exist or has no `http_port`, or with an `allow_direct` entry that is not exactly `host:port` (an IP address or a host name, a port from 1, no wildcards) or more than 32 of them. `routes::remove` refuses a route a worker is assigned to, naming the workers, and `routes::set` refuses a change that leaves an assigned worker with a way out it cannot follow. `assignments::set`, `::remove`, `routes::set` of a route an assigned worker uses, and `egress::use`, refuse a caller that is itself assigned to a route (`caller_routed`), as the engine names the calling worker.

`tailscale::egress::on-assignment-changed` is called whenever a change loosens a worker's routing, however it was made (through these functions, `configuration::set`, or while this worker was stopped): `{event_id, worker, change, before, after, caller, at}`, with `change` one of `removed` (the assignment is gone, so its traffic leaves straight from the host), `on_down_direct` (`on_down` became `direct`) or `allow_direct_added` (an entry was added; one change can raise this and `on_down_direct` both). `before` and `after` are the assignment (`after` null once removed), `caller` the worker that called `assignments::set` or `::remove` for exactly that change (noted once the change is stored, so it is null when the change came another way, or when this worker wrote the file before the call had noted it), and `at` when this worker wrote the change into the launcher's file, where it is found. When the file it replaced could not be read, nothing tells what changed since, and one event says so: `change: "unknown_previous"`, with `worker`, `before` and `after` null. A new assignment, a move to another route, or `on_down` back to `fail` raises nothing. An event goes out only while something observes it; until then it waits, up to 64 of them (the oldest dropped first), and goes out on the first pass that finds an observer, so a change made while this worker was stopped still arrives after it starts again, before its observers have registered. `event_id` is the same for the same change written at the same time: drop one you have seen.

An assignment can still go wrong behind the functions' back: a route taken out through `configuration::set`, or an assigned worker added to `unroutable`. That never fails the worker's settings or its start. The assignment is kept, `list` shows it with `route_exists: false` or its `error`, and the launcher refuses to start that worker (exit 78) until the assignment is fixed or removed. A route changed by hand to a port still kept for another route or gate (see below) is held back the same way rather than failing the settings: it runs nothing and binds none of its ports, `status` gives it `up: false` with the reason (`egress.routes.<route>.<field> <port> is still kept for another route or gate …`), its workers' assignments carry that `error`, and it runs once the port is free or changed.

**The wrap line.** A Compose file starts each worker as `sh -c <run line>`. A deployment's definition wraps every worker's run line so the launcher starts it:

```sh
workers/tailscale/tailscale egress-run --assignments <file> [--mask <path>]... -- '<run line>'
workers/tailscale/tailscale egress-run --self -- '<run line>'    # the tailscale worker's own
```

The run line is ONE argument: put it in single quotes and write each `'` inside it as `'\''` (end the quote, an escaped quote, a new quote). `node -e 'go()'` becomes `'node -e '\''go()'\'''`, and `cd app && node dist/index.js` becomes `'cd app && node dist/index.js'`. The launcher runs it with `sh -c`, `sh` found on `PATH`, as Compose would have (Compose names `sh`, not `/bin/sh`). Left unquoted, Compose's shell splits the line before the launcher sees it: in `egress-run ... -- node a.js; node b.js`, `node b.js` runs after the launcher, outside it, and every `;`, `|`, `&&`, `||` and `&` escapes the same way. So the launcher takes only one argument after `--` and refuses several (exit 64) instead of guessing at a line the shell has already taken apart. There is no form that takes a program and its arguments: a generated wrap never needs one, and a second form would be a second quoting rule to get wrong. `tailscale::launcher::wrap::wrap_run_line` and `wrap_own_run_line` build these lines, quoting included; generate them with those, or follow the rule exactly.

`--assignments` names the file the tailscale worker writes, explicitly: the launcher never guesses where it is, and refuses without it (exit 64). The tailscale worker's own run line says `--self` instead, which runs in place without reading the file, so its Compose key never has to match a name. `--mask <path>` hides one more path inside a routed worker's namespace (an argument of the wrap, never a setting); the path must exist.

**The launcher.** The worker writes `egress-assignments.json` into its state folder (`$III_TAILSCALE_STATE_DIR`, else `$III_COMPOSE_DIR/data/tailscale`; `$III_TAILSCALE_EGRESS_ASSIGNMENTS` names another file) whenever its settings load or change, even with no assignment at all, in one step and readable by its user only. It holds each route's gate ports, the fallback gate ports of routes used with `direct`, the assignments with their `allow_direct` and any `error`, the routes' state folder (`state_root`, which it creates), `written_at`, `retired_ports`, and `previous_unknown_since` when the file it replaced could not be read.

**Released ports wait.** A launcher started from an earlier file keeps relaying to the ports that file named until its worker restarts. So a gate port belongs to a route and a role (`socks5`, `http`, `direct_socks5`, `direct_http`), and `routes::set` and `assignments::set` give no route or gate a port that may still reach another: one the file names for another route or role; one a running launcher relays to for another (each launcher records the ports it relays to in its `running` entry, below), however old the file it started from; and one retired. When a route is removed or one of its ports changes, each port the previous file gave it is written into the new file's `retired_ports` with its route, its role, when it was retired, and the workers assigned to that route then or waiting for a restart. It stays retired until at least ten minutes have passed, no running launcher relays to it, and every one of those workers has restarted. Only the same route in the same role may take it back: a route's main gate port that came back as its own fallback gate would carry an `on_down: fail` worker's traffic straight out while the route is down. `routes::set` refuses such a port asked for by number. The retired ports live in the file rather than the worker's settings: they describe what launchers were started from, which is the file, and a setting anyone may change could drop them. A pending restart lives in the worker's memory, so after the tailscale worker itself restarts only the ten minutes and the running launchers hold. When the file cannot be read, nothing is handed out (`unavailable:`, naming why), and a change that hands out no port goes through. The worker then rewrites it from what it last wrote; if it wrote none since it started, it says so in `previous_unknown_since` and hands no new port out for ten minutes, since the damaged file's retired ports are lost (the running launchers' ports still hold). Ports already held by the worker are skipped as before. Then it asks Compose to restart (`compose::restart`) each worker whose way out changed, so it starts again inside or outside its route. A restart stays pending until Compose says it happened. Each has a timeout of its own, `egress.restart_timeout_seconds` (60 by default, since Compose stops the worker and waits for it before starting it again), no second restart of a worker starts while one is in flight, and after one fails the next waits 10 seconds, doubling up to 5 minutes. One that times out or errs may still have happened: before counting it as failed, the worker reads the worker's `running` entry, and a launcher that started after the request with the way out the file now gives it (its route, `on_down` and gate ports) settles the restart, so a slow Compose is not asked again. A worker moved off every route leaves no such entry, so its restart is asked again until Compose answers; restarts run beside the pass, so steering the routes never waits on them. A pending restart lives in the worker's memory: if the tailscale worker itself restarts first, that worker keeps its old way out until it next restarts. The launcher, started with the worker's environment, reads the file:

- **No assignment**: the run line replaces the launcher (`exec`), so its pid, command line, process tree and signal mask are exactly what they would be without it. (Rust empties the signal mask before an exec; the launcher sets the one it was started with again, here and for a routed worker.)
- **No file yet**: it waits up to 120 seconds for the tailscale worker to write one, checking four times a second, then exits 75 naming the file. It never starts a worker, assigned or not, while it cannot tell. Start the tailscale worker first (`start_after: [tailscale]`). `III_TAILSCALE_EGRESS_RUN_WAIT_SECONDS` shortens the wait, for tests only; it never lengthens it past 120.
- **A file it cannot read or parse, an assignment with an `error`, a route not in the file, no `III_WORKER_NAME`, or an `III_URL` not on loopback**: it says why and exits 78 at once. This fails closed: one damaged file stops every worker from starting until the tailscale worker writes it again, rather than starting any of them unrouted.
- **Assigned:** the run line runs in new user, network, mount, IPC, UTS and pid namespaces (`unshare --user --map-root-user --net --mount --ipc --uts --pid --fork --mount-proc --kill-child`), whose only network is its own loopback; System V shared memory, semaphores and message queues, POSIX message queues and the host name are its own. Before the worker starts, the launcher inside:
  - stops mounts propagating (`mount --make-rprivate /`) and covers `/run`, `/var/run` (unless it is a link to `/run`), `/tmp`, `/var/tmp`, `/dev/shm`, `/dev/log` (the host's syslog socket, under `/dev/null`, unless it is a link into a masked folder), the routes' state folder (their `tailscaled.sock` LocalAPI sockets), the assignments file's folder (and with it the counts below) and every `--mask` with an empty private folder (a file with `/dev/null`), and mounts a fresh `mqueue` of its own on `/dev/mqueue` when that exists; a worker whose working folder is a masked path or under one refuses to start (exit 78), since it would start in an empty folder;
  - brings `lo` up and serves, at the same port numbers as on the host, the engine's port (from `III_URL`, which must be on `127.0.0.1`) and the worker's SOCKS5 and HTTP proxy ports;
  - sets the namespace's limits on new namespaces to 0, and gives up every capability for good: the bounding set, effective, permitted, inheritable and ambient sets emptied, securebits locked so that running anything as uid 0 grants nothing, `no_new_privs` set, and itself made non-dumpable, so the worker (the same uid) cannot trace it or open its descriptors;
  - reports in, and starts the worker in a process group of its own, as its child.

  Each connection the worker opens to one of those ports crosses to the launcher outside as a file descriptor over a socket pair the two share, which has no path anything else could open. Outside, the engine's connections go to the engine's port. The proxy ports' go to the worker's **proxy front**, which reads the first request (a SOCKS5 `CONNECT` by name, IPv4 or IPv6, an HTTP `CONNECT host:port`, or a request with an absolute `http://` URI): exactly one of the worker's `allow_direct` entries (a name matched ignoring case and a final dot) is dialled straight from the host as the entry itself spells it, never as the client did (the name resolved on the host; a private address is allowed, which is the point), and anything else is handed to the route's gate (or its fallback gate under `on_down: direct`) with the bytes already read, so the gate decides as it would for any client.

  Before it relays to a gate, the front checks whose socket its connection reached: while the tailscale worker is stopped or restarting its ports are free, and a process of another user could bind one and receive what the worker sends. On Linux, once the connection to `127.0.0.1:<gate>` is open and before a byte goes through it, the front finds the gate's side of that very connection in `/proc/net/tcp` and `/proc/net/tcp6` (local `127.0.0.1:<gate>` or `::ffff:127.0.0.1:<gate>`, remote the front's own end) and relays only when its uid is the launcher's own. So a process that takes the port the moment the gate lets it go gets the connection refused, not the traffic: there is no gap between a check and the connect. A side not yet accepted, which some kernels list as uid 0, is looked at again for up to a second; one that has already closed (a gate that refuses closes at once) is let through, since nothing reads what is sent to it. Otherwise the front closes the connection and refuses the worker's request (SOCKS5 reply 2, or HTTP 502 whose body says whose port it is, or that nothing listens there), counts it as a failure, and says why on standard error once per reason. The tables are read off the front's event loop. A process of the same uid passes: every worker runs as that user, and one that could bind the port could as well rewrite the worker's binary or its state, so the check keeps out other users, not other programs of the same one.

  The worker gets `ALL_PROXY=socks5h://127.0.0.1:<socks5>`, `HTTP_PROXY` and `HTTPS_PROXY=http://127.0.0.1:<http>` (lower-case too), at its route's port numbers, `NO_PROXY=127.0.0.1,localhost` so the engine stays direct, and `NODE_USE_ENV_PROXY=1` for Node's own `fetch`. The launcher passes each SIGTERM, SIGINT, SIGHUP or SIGQUIT it gets on to the worker's process group, the same signal once within a second however many copies reach it (Compose may signal the launcher's whole group and the launcher together), so a later or a different one (a hang-up, then a termination) still reaches the worker; it waits for the worker and exits as it did (its code, or 128 plus the signal). A hang-up or a quit does not end the launcher at once, which would kill the worker with it. Of those four, a signal the launcher was started ignoring (under `nohup`, say) is ignored in the worker too, as it would be without the launcher: handling it to pass it on would otherwise reset it to its default in the worker.

**Exit codes.** 64: the wrap line is wrong (no `--assignments`, or the run line in several arguments). 70: the namespace could not be made: `unshare` missing, `unshare` failing before the inside reports in (its own message is printed, such as user namespaces being refused), or a step inside failing. 75: the assignments file did not appear within 120 seconds. 78: the worker's assignment cannot be followed, or the file cannot be read. 126 and 127: `sh` cannot be run. Anything else is the worker's own.

**What is enforced.** Code in a routed worker, whether or not it honours the proxy variables, can open no network path but the engine's port and its proxy front, and through the front reach only its `allow_direct` entries and its route's gates. Nothing else on the host's loopback, no other address, and no name server: names resolve only through the proxies (`socks5h`, or the HTTP proxy's `CONNECT`). It cannot reach another worker's connections into its namespace (there are no paths, and its `/proc` shows only its own processes and the launcher), a route's LocalAPI, a host resolver's socket under `/run` (`nscd`, `systemd-resolved`, D-Bus), or anything else in the masked folders, nor the host's System V shared memory, semaphores and message queues or POSIX message queues (another worker's included), and it holds no capability to undo a mask, make a namespace, or trace the launcher. With `on_down: fail` its proxies lead to the route's own gates, which refuse while the route is down. With `on_down: direct` they lead to the route's fallback gates, which forward to the route's daemon while the route is up, exactly as its own gates do, and while it is down act as a plain proxy that dials straight from the host (SOCKS5 `CONNECT` with names resolved on the host, HTTP `CONNECT`, and plain HTTP). That proxy reaches public addresses only: it resolves names itself, refuses every address that is not global unicast (loopback, unspecified, private, link-local, CGNAT `100.64.0.0/10`, unique-local, multicast, broadcast, documentation, and the IPv4-mapped forms of all of these) and connects to the exact address it checked, so a name cannot resolve again to another; a refusal names the destination (SOCKS5 reply 2, or HTTP 403 with why). Transition addresses count as not public, since each carries an IPv4 address the check never sees: 6to4 (`2002::/16`) and its relays (`192.88.99.0/24`), Teredo (`2001::/32`), and NAT64 (`64:ff9b::/96`, `64:ff9b:1::/48`), so the fallback never dials a NAT64 destination even where the host's network has a NAT64 gateway. Every connection it opened while the route's gate was closed is cut as soon as the gate opens again, each time it goes from closed to open: after the route was down, after the bus watch closed it, or after its lease ran out with no pass to renew it. A connection decided at the moment the gate opens is cut too, never left running straight out. Removing the route, or changing its fallback ports, cuts every connection its fallback gates serve. The route's own gates stay fail-closed either way. The fallback gates take their ports as soon as the route has both set, and refuse every connection while no worker uses the route with `direct`.

**What is not.** A routed worker's own code and libraries cannot send traffic except through its route. A worker that reconfigures the platform over the engine (its own assignment, its run line) is outside this, like every other engine function, until the engine can vouch for which worker is calling. A routed worker can still call any function on the engine: `iii-permissions.yaml` and agent-guard govern what agents may call, not what workers call. That includes calling an unrouted worker that then reaches the network for it, and functions that change its own assignment or its run line, which would turn its routing off at its next restart; this launcher does not stop that. The guarantee covers a worker's code and libraries sending traffic, not a worker written to reconfigure the platform. Two things narrow it: `assignments::set` and `::remove`, `routes::set` of a route an assigned worker uses, and `egress::use`, refuse a caller the engine names as a routed worker (`caller_routed: <caller> is routed and may not change egress routing`), though the engine takes each worker's word for its name; and every change that loosens a worker's routing, however it was made, raises `tailscale::egress::on-assignment-changed`. `assignments::list` reports beside each assignment the way out its running launcher applied (`running`), so a check of the deployment can flag a worker whose running route differs from its assignment; this worker fails nothing over it. Every worker runs as the same user, so the files a routed worker can write outside the masks are the same as any other worker's: its own data, other workers' code and data, and the tailscale binary itself, which the next start of any worker runs. Hide what a routed worker must not see or change with `--mask`. A unix socket outside the masked folders (one under a home folder or a compose folder) can still be opened by path; mask its folder. The counts in `traffic` are a report written by the launcher outside the namespace, which an unrouted worker of the same user could overwrite; they control nothing.

**Its counts.** The proxy front counts the connections it carried since the worker last started, those that failed or were refused, and how long the way out took to answer (95th percentile over the last 512), and writes them every five seconds (when they changed) and at exit to `egress-traffic/<worker>.json` beside the assignments file, readable by its user only, in a folder every routed worker's namespace masks. `assignments::list` reads it into `traffic: {connections, failures, p95_connect_ms, since}`, or `null` when there is none. The same file says what the launcher applied (its route, `on_down`, the gate ports it relays to, and its own pid on the host), written as it starts the worker and set to null as it exits on its own or on a signal it handles (and by a later launcher that starts the worker unrouted), which `list` shows as `running`. A launcher killed outright (SIGKILL, a host that stops) cannot clear it: `list` then marks it `stale: true`, by checking whether that pid still exists, and the ports it names no longer hold. A file, not a call over the engine: the launcher would otherwise have to join the engine as a worker of its own, for every routed worker, to report four numbers.

**What cannot be routed.** An engine's in-process workers have no command of their own to start. A worker that serves a port on the host's loopback for others cannot be routed either, since a routed worker's listeners are inside its namespace, where nothing outside reaches them. List them in `unroutable`.

The launcher needs Linux with unprivileged user namespaces (`kernel.unprivileged_userns_clone` where the kernel has it, and no seccomp or AppArmor profile that refuses them), a `/proc` the namespace may mount a copy of (true on a host, not in a default Docker container), and util-linux `unshare` on `PATH`; it needs no `ip`, `mount` or bubblewrap binary. Elsewhere, an assigned worker refuses to start. `tests/egress-run-namespace.sh` proves it in a Linux container with Docker, and prints a table of each way out it tried and what it got.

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
- Device reads (`devices::list`, `get`, `routes::list`) need approval: with an admin credential they read owner logins, hostnames and subnet routes across the credential's whole inventory, not just the peers this node sees; an operator who wants agents to read that inventory grants those three in `iii-permissions.yaml` explicitly. The other admin API reads (`keys::list`, `get`, `policy::get`, `validate`, `preview`, `dns::config::get`, `users::list`, `get`, `tailnet::settings::get`) are allowed for agents by default. `api::get` reads any admin API path (audit logs, invites and the like), so it needs approval, as does every admin API change, `api::call` included; `api::call` never saves the access policy (that is `policy::set`, with its validation and rollback). A credential `api::call` or `keys::create` mints is stored for the `consumers` the caller names, so approving the call approves who may read it. Changing the policy, a device's tags or routes, users or DNS can cut devices off, including the one you are on; the admin console stays reachable over the internet to undo it.
- `egress::status`, `egress::verify`, `egress::routes::list` and `egress::assignments::list` are allowed for agents; `assignments::set` and `::remove` restart a worker and change where its traffic goes (and, through `allow_direct`, which private destinations it reaches), so they need approval. Routes are settings, so only whoever may change the worker's settings adds one. Each route's daemon listens on its own loopback port, behind the route's gate, which unrouted local processes could reach directly; routed workers reach neither it nor the daemon's LocalAPI socket.
