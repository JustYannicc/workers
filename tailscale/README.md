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

`tailscale::connected` succeeds only while Tailscale is running and online on this machine, and fails otherwise, for a caller that needs a yes or no. It names neither the node nor the tailnet.

Publish the Console to your own devices, then send a file to your phone:

```bash
iii call tailscale::share mode=serve https_port=443 path=/
iii call tailscale::file::send --json '{"paths":["/Users/me/report.pdf"],"target":"phone"}'
```

`tailscale::share` returns the HTTPS link and its QR code; `mode=funnel` publishes to the internet and needs `allow_funnel: true` in the configuration plus `confirm_public: true` on the request. `tailscale::serve::add` publishes any local port, loopback URL, or directory the same way. Stopping a Funnel route (`share::stop` / `serve::remove` with `mode=funnel`) removes public access and keeps the tailnet route, and is refused while the port serves other paths publicly (Funnel is per port); `mode=serve` removes the route. `serve::reset` with `confirm=true` removes only the routes the worker published.

The full catalogue lives in [`skills/SKILL.md`](https://github.com/iii-hq/workers/blob/main/tailscale/skills/SKILL.md) and in `iii call engine::workers::info name=tailscale`.

## Configuration

Settings live in the `configuration` worker under the id `tailscale`; edit them in the Console's global Settings modal (the worker's own form, below in Egress routes) and the worker reloads without a restart. An optional `--config <file>` YAML seed is used only when the entry is first created.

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

1. `auth::get_token` with `{ "provider": "tailscale" }` (`api.auth_provider`), when a worker serves it (the worker checks `engine::functions::list` first, so an engine without one logs nothing). It answers `{ "access_token": "...", "expires_at": <unix seconds> }` (connect adds `"type": "oauth"` for a client it reads to its owner), or `{ "api_key": "..." }`. A `null` answer (no account, or one that needs a person after its client was refused) is no credential: routes say `no_account` either way, and a fixed client comes back when the person links it again on the Connections page. This keeps the OAuth client in the vault and gives the worker only short-lived tokens.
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

**Tailscale as a connected account.** At start, while a `connect` worker serves `connect::services::register` (the worker checks `engine::functions::list` first), the worker registers the `tailscale` service: an OAuth client (`client_credentials`, its token endpoint taking the client in the form body) with the scope `all`, which is complete access to the tailnet and covers every device tag, and where a person makes one (the admin console's Trust credentials page, with **All** ticked for Read and Write). A client made with fewer scopes is refused a token. A person then connects Tailscale once on the Connections page, and the worker gets short-lived tokens from `auth::get_token`; it never sees the client's secret. This needs connect to read a `client_credentials` service's tokens to its owner alone (`read_by: "owner"`), which requires a version of connect that supports owner reads. So the worker first reads connect's registration schema (`engine::functions::info`) for `read_by` on `client_credentials`; where it is missing, it registers the row with `connecting.not_yet`, which offers no form, so nobody links an admin OAuth client that any worker could then use through `connect::request`. Where connect offers it, the row still goes up with no form first, and the form is added only once `connect::services::list` names the worker as the service's `read_by_owner`; a connect that lists it without that, or does not list it, or refuses the form, keeps the row with no form. A service connect does not list yet (it lists one only while it sees its worker running) is asked about again a minute later, and a connect that refused, or cannot read tokens to the worker yet, every five minutes, so an upgraded connect is picked up without a restart. Until then the worker keeps running, logs the change once, its egress routes say so (`connect_refused`), and the settings' OAuth client below still works.

**What the row shows.** Most of the worker drives this machine's own Tailscale and needs no account, so the row's first entry is **This server's own Tailscale connection**: **Connected** while `tailscale::connected` succeeds, an error when it doesn't. The account stands under it, for managing devices, access rules, DNS, keys and users. The worker says so in both registrations (`connecting.without` and `connecting.adds`), so it is there too while no account can be connected yet. An older connect drops the two fields when it stores the description and shows the row as before, and a worker that is registered doesn't register again by itself. So upgrade connect first, or restart this worker after it.

The token is kept in memory until a minute before it expires and renewed once when the API refuses it. `base_url` takes only `https://api.tailscale.com`, since the token and the client secret go there; a loopback stand-in (for tests) also needs `III_TAILSCALE_API_LOOPBACK=1` in the worker's environment, which the settings cannot set; requests never follow a redirect and never leave it.

The settings' own OAuth client (`api.oauth_client_id`) may have fewer scopes: `devices:core`, `devices:routes`, `auth_keys`, `policy_file`, `dns`, `users` and `feature_settings`, and their `:read` forms. Without `all`, it sets only the tags it carries or owns in the policy's `tagOwners`.

**Access policy.** `policy::set` takes the etag from `policy::get` and refuses when the policy changed since; validates the new policy with its own tests plus `api.policy_required_tests` and saves nothing when one fails; and keeps the version it replaces in a [`state`](../state) scope it claims at start (`state::claim-namespace`, which takes it out of the public `state::*` functions; a record found there before the claim is dropped), saving nothing when it cannot. After a timeout or a 5xx the save may have landed, so the kept version stays. `policy::rollback` restores it by the `rollback_id` `set` returned, validating it like any save, and only on the tailnet that kept it, even with `force`: the tailnet named in `api.tailnet`, or with `-` the tailnet whose devices the credentials list (so `policy::set` with `-` needs `devices:core:read`, and saves nothing without it). Warnings alone (`"warning(s) found"`) do not stop a save. The claim's own accessors (`tailscale::state::*`) do not check their caller, so a program on the engine could still write there; the worker's permissions deny `tailscale::state::*` to agents. Use the required tests so a policy can never take away your own access, for example:

```yaml
policy_required_tests:
  - src: you@example.com
    accept: ["tag:server:22", "tag:server:443"]
```

`authorize`, `expire`, `rename`, `tags::set`, `key-expiry::set` and `ip::set` read the device back after the change and answer `{ device, applied, refreshed, refresh_error }`. A failed change is an error. Once the change has succeeded it stands: when the read back fails, the call still succeeds with `refreshed: null` and `refresh_error` saying why (`<code>: …`), so retry only `devices::get`, never the change.

**Credentials never pass through a function.** Answers have every key, token and secret withheld (`"[withheld]"`). `keys::create` stores a new auth key or OAuth client secret in `secrets` under the name given in `store_as`, created only if the name is free (checked before the key is minted), and returns `secret://NAME`. From `secrets` 0.2.7 on, this worker sends that worker's manager token when it stores a new key or forgets a route's key. It reads the token from the file `secrets::status` names, so it must run as a user who can read it, or from `III_SECRETS_MANAGER_TOKEN` when `secrets` uses that. If it cannot, or `secrets::status` does not answer, it refuses a key other workers are to read before making it, and logs a warning for one of its own. **What was created and cannot be stored is deleted at Tailscale again** (a key, an OAuth client, an OAuth app, a webhook), and the error says so; when that fails too, the error names it, so you can delete it by hand. If `secrets` cannot say whether it stored the value, it is deleted all the same, and the error says what the name may hold: a dead credential, or a working one where nothing could be deleted. A rotated webhook, a new tailnet and a federated identity (which has no credential) are never deleted, only named. If Tailscale's own answer is lost, nothing can say whether something was created: look there. `api::call` refuses, before sending, a body that carries a credential as a value. A credential field may name `secret://NAME` only when `api.body_secrets` lists it, and never the worker's own OAuth client or API key. A secret listed there can still be sent wherever the call points it (a log-streaming endpoint takes any URL), so list only what callers may use that way. `store_secret_as` is accepted only by calls that create a credential. Calls that mint a credential (keys, webhooks, rotations, OAuth apps, new tailnets) need `store_secret_as`.

## Egress routes

An egress route sends the traffic of the programs pointed at it out through a chosen exit node, without touching the host's own Tailscale: a site that must see one address (home, an office) gets it, and nothing else on the host changes. Each route runs a userspace `tailscaled` of its own (its own node on the tailnet, its state under `egress.state_dir`, no TUN device, no root) with the route's exit node fixed, and serves a SOCKS5 proxy on loopback.

```yaml
egress:
  tailscaled_binary: tailscaled       # the daemon, run once per route
  state_dir: ""                       # empty: $III_COMPOSE_DIR/data/tailscale-egress
  check_seconds: 5                    # how often each route's daemon is read
  check_url: https://api.ipify.org    # answers with the caller's public address, for egress::verify
  key_expiry_minutes: 60              # how long a key the worker makes for a route's node stays valid (1 to 1440)
  mint_every_minutes: 10              # at most one attempt to make a route's key per this many minutes (1 to 1440)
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
      auth_key: ""                    # empty: secret://TAILSCALE_EGRESS_<ROUTE>_AUTH_KEY, made by the worker
      tag: tag:egress                 # the one tag the route's node carries
      account: ""                     # a connected Tailscale account by name; empty: the worker's own credential
      hostname: ""                    # empty: iii-egress-<route>
      expect_addresses: []            # expected exit addresses; empty requires a public exit endpoint
      locked: false                   # true: the worker keeps the route as it is until it restarts
```

The `listening` fields in `egress::status` report the worker's actual SOCKS and HTTP listeners. Wait for `up` and the listener you need. For address verification, `egress::verify` fetches the check page through the SOCKS gate. It requires the returned IP to match either a configured address (`expected_by: "list"`) or, with an empty list, a public endpoint of the active exit node reported by this route's daemon (`expected_by: "tailnet"`). The daemon's connection to the exit node decides. In an address family where that shows no public address (behind a relay, or connected over the other family), the endpoints the exit node reported to the tailnet count instead. When neither shows one, verification fails until an expected address is configured or an endpoint becomes visible.

A program sends its traffic through the `proxy` that `tailscale::egress::status` returns (`socks5h`: the route's node resolves names, through the exit node when it offers DNS, else with this host's resolver; the traffic itself always leaves at the exit node). Before a burst of calls it asks `status` or `verify` and stops when `up` is false; `reason` says why.

**It fails closed.** The route's port is the worker's gate, not the daemon's: it forwards a connection to the daemon's own proxy only while the route is up (its node signed in, its exit node in use and online) and refuses it otherwise. A daemon that has just started, before its exit node takes effect, is never reachable through it, and with `fail-closed` the exit node never changes: while it is down, traffic through the route fails and nothing leaves directly. When the route goes down, connections the gate already forwarded are cut too. Besides reading each daemon every `check_seconds`, the worker follows each daemon's IPN bus and closes the gate as soon as its node stops running, its exit node changes, or the exit node stops offering its routes, rather than at the next pass. A node that stops running clears its routes, after which the daemon's proxy would dial directly; tailscaled reports that just before it reconfigures, so what is left open is the time the report takes to reach the worker, around a millisecond. (While an exit node is set, tailscaled drops what it cannot send through it rather than sending it directly.) The route daemons need `tailscaled` 1.102 or later for the bus to report peer changes; older ones still close the gate on the state and exit-node changes. Changing a route's node by hand takes its socket, in a folder only the worker's user can open. Only a later pass that reads the daemon again reopens the gate, and not while the worker cannot follow the bus. An open gate holds for a lease each pass renews (a minute plus four `check_seconds`, plus a minute per route), so if passes stop, it closes by itself. `fail-over` moves to the next online node in `exit_nodes` and back once an earlier one has been online for `switch_back_minutes`.

An exit node can look online and pass no traffic. With `probe_seconds` on, the worker fetches `check_url` through the route's daemon on that interval, and after `probe_failures` failures in a row the node in use counts as down for `switch_back_minutes` (fail-over moves on; fail-closed stays down). The route is then up only once a probe through its exit node has passed, after every start and every switch.

`egress::status` says where a route stands in one word, `state`: `needs_account` (Tailscale is not connected, so no key can be made), `not_set_up` (a person has to change something), `starting`, `exit_offline`, `probe_failed` or `up`. When a person has to act, `reason_code` names it and `reason` says it in words, never as an HTTP status: `no_account`, `account_refused`, `connect_refused`, `missing_scope_auth_keys`, `missing_scope_devices_core`, `tag_not_in_policy`, `tag_not_owned`, `approval_needed`, `tag_missing`, `bad_account`, `daemon_unavailable`, `daemon_crashing`, `key_refused`, `sign_in_failing`, `state_folder_in_use`, `key_records_unreadable`, `key_unreadable`, `key_not_mintable`, `secrets_unavailable`, `mint_failed`.

The worker's settings in the Console (Settings, then Workers, then Tailscale) are its own form: its egress routes first, each with its state in words and the exit nodes its own node sees (`tailscale::egress::exit-nodes::list`, read from the route's daemon, so a route on another account shows its own tailnet's), where **Use** puts one first in the route's `exit_nodes`; then every other setting, drawn from the configuration's schema. New routes start with the route name as their exit node and the first unused proxy port from 1055. Change the name of the exit node if needed. Credential fields accept only secret references (`secret://NAME`). Apply a complete JSON edit to the draft before saving. Clearing the guard editor leaves the guard intact. Use `{}` to refuse all guarded changes. Nothing is written until the Console's own Save. A link to one route's exit nodes is `#/configuration/workers/<configuration id>/egress/routes/<route>/exit_nodes` (`tailscale::configuration-id` answers the id, `tailscale` unless `III_CONFIG_NAME` renames it), and the form brings that route into view. The Tailscale page's **Egress routes** section shows each route live with a link there; it no longer chooses itself. Another page opens it with `host.panels.open({ pageId: "tailscale", context: { section: "egress-routes", route: "<route>" } })`, which brings that route's card into view. `tailscale::egress::routes::exit-node::set`, the page's old write, stays page-only and denied to agents, and nothing calls it now.

`tailscale::egress::on-changed` is called with the route's state on every change, and `cause` says why: `started`, `exit-node-down`, `exit-node-back`, `switched-over`, `switched-back`, `probe-failed`, `by-hand`, or `outside` (the route's daemon was pointed at another exit node by something else; the worker puts its own choice back). `tailscale::egress::use` sends a route through one of its exit nodes by hand for `hold_minutes`, and `exit_node: null` hands it back.

If the list of keys in `egress-keys.json` cannot be read, a route needing a new key reports `key_records_unreadable`. Other routes can keep running. Repair the file or restore it from a backup before retrying.

One worker process runs a state folder's routes: it holds a lock on `.egress.lock` in `egress.state_dir` while it runs, and a second worker given the same folder starts no route and says so (`state_folder_in_use`). Each machine runs its own `tailscale` worker for its own routes, since a route's proxy listens on that machine's loopback. Several machines on one engine keep apart by engine namespace: share a machine's worker through [`mesh`](../mesh), or start it with `III_NAMESPACE` and `III_CONFIG_NAME` set, and call `tailscale::egress::*` in that namespace. Besides its proxies on loopback, each route's daemon listens on a UDP port for WireGuard, on every interface, as any Tailscale node does: `wireguard_port`, or one the system picks when that is 0. Set it, and a firewall or a check of the machine's listening ports can tell the daemon's port from anything else. `egress::status` says whether a route's daemon runs (`daemon`): a route whose node has never joined and has no key runs none.

The route's node needs an [auth key](https://tailscale.com/kb/1085/auth-keys), and the tailnet policy must let the route's `tag` use exit nodes (a grant to `autogroup:internet`). With Tailscale connected, the route makes the key itself when its node has to join and its key does not resolve: through `keys::create`, tagged with exactly the route's `tag`, single use, not ephemeral, preauthorized, valid for `key_expiry_minutes`, stored straight in `secrets` under the route's `auth_key` name for this worker only, so no value reaches an answer, a log or a trace. The credential must be allowed the tag: a client with the scope `all` has every tag, any other carries it, or a tag that owns it in `tagOwners`. A key the worker made is spent once the node joins, once it expires or once Tailscale refuses it, and a new one is made only when the node has to join again (its state folder gone, its device removed), at most once per `mint_every_minutes`, kept across restarts. The secret under the route's name is replaced only when it holds one of the worker's own keys for the route (the id in `tskey-auth-<id>-…` is one it recorded), only once a credential is there, and only by `secrets::compare-and-set` against the value read, so a key the person stores meanwhile wins; any other key there is the person's and stays. A replaced key whose node never joined is deleted in Tailscale. A key made with other tags, or one whose store did not succeed, is never stored or used and is deleted in Tailscale; a store that failed but landed counts as the route's key. `egress::keys::list` shows each key with the tag it was asked for (`route_tag`), the tags Tailscale gave it, and whether it was `rejected` (never stored or used), `retired` (replaced before its node joined), `refused` (Tailscale refused it at sign-in) or `deleted`; a deletion that failed is asked again on later passes, five times at most. The worker keeps the newest 50 records, and any older one whose deletion Tailscale has not confirmed until its key has been expired for a day (an expired key adds no device); an older record whose key was deleted, or spent and never to be deleted, goes. A device still waiting for approval is approved through `devices:core` only when its StableID, node key and tags are the route's own; every running node must report exactly the route tag, including after a restart or a manual sign-in. A missing identity or extra tag keeps both gates closed. `tailscale::egress::keys::list` lists the keys the worker made and their tags as the tailnet reports them, never a value, so a check can fail on a key wider than its route's tag. A route's `account` names one of several connected Tailscale accounts: everything that route does with the admin API (its key, its device's approval, the policy read) asks `auth::get_token` for `tailscale::<account>` and the account's own tailnet (`-`), never the worker's own credential, `api.tailnet` or the settings' OAuth client, so routes on different accounts never share a token. The name is connect's (lowercase letters, digits and dashes, 32 at most); any other keeps the route from starting (`bad_account`). Status and the page name the account; the `on-changed` event never does. The worker-wide admin functions keep `api.auth_provider`. Without a connected account, a correctly tagged key stored by hand (`routes::set` with `auth_key`, or `keys::create`) works as before. The key goes to the CLI as a file readable by this user only, removed straight after, and is used once: the node keeps its identity in its state folder. A route whose node has never joined starts nothing, no daemon and no ports, until its key resolves; it looks for the key once a minute and logs only when the reason changes.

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
- `egress::status` and `egress::verify` are allowed for agents; routes are settings, so only whoever may change the worker's settings adds one. Each route's daemon listens on its own loopback port, behind the route's gate, which local processes could reach directly.
