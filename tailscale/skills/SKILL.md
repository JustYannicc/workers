---
name: tailscale
description: >-
  Operate this host's Tailscale node and administer the whole tailnet from iii:
  connectivity and peers, exit nodes and preferences, Serve and Funnel,
  Taildrop, certificates, and through the admin API every device, auth key,
  the access policy, DNS, users and settings. Use it for anything a person
  would otherwise do with the `tailscale` CLI, the Tailscale app or the admin
  console.
---

# tailscale

The tailscale worker drives the installed `tailscale` CLI on the Console host
and exposes its whole surface as typed functions, plus a Console page; its
tailnet functions use Tailscale's admin API and act on every device. Every
function returns structured data with keys, secrets, and capability maps
stripped; every command that changes network reachability or node behaviour
is approval-gated. Requires Tailscale installed on the host; most functions
also need the node signed in and connected.

Publishing has two visibilities. Serve is tailnet-only: reachable by devices
signed into this tailnet, with Tailscale identity headers on every request.
Funnel is public: reachable by anyone with the link, no identity headers,
ports 443/8443/10000 only, and it needs `allow_funnel` in the worker
configuration plus `confirm_public` on the request. Stopping a Funnel route
keeps it on the tailnet only, refused while its port serves other paths
publicly; stopping a Serve route removes it. The worker never runs `serve reset` or `funnel reset`;
`serve::reset` with `confirm=true` removes only the routes it published itself.

## When to Use

- A person asks whether Tailscale is connected, which devices are on the
  tailnet, what this node's Tailscale IP or MagicDNS name is, or why a peer
  is slow (DERP relay vs direct path).
- A person wants a link or QR code to open the Console, or any local port,
  service, or directory, on another device.
- A person wants to route traffic through an exit node, accept or advertise
  subnet routes, change hostname, shields-up, SSH, DNS, or auto-update.
- A person wants to send a file to another device or collect files from the
  Taildrop inbox, get an HTTPS certificate for this node, switch accounts,
  check tailnet lock, or update the client.
- A person wants a device approved, tagged, removed or routed, an auth key, the
  policy, DNS, users or settings changed, or traffic out through an exit node.

## Boundaries

- Reads (`status`, `peers::list`, `netcheck`, `whois`, `serve::list`, …) are
  allowed by default; everything else is approval-gated: ask once per action.
- Every `devices::*` function goes to approval, reads included, unless an
  operator granted it: the admin API reads every device the credential sees.
- A device write answering `refreshed: null` has applied: retry only `devices::get`.
- Never publish publicly (`mode: funnel`) without the person's explicit yes,
  saying anyone with the link can open it. Funnel needs a one-time admin
  approval: until then `share`/`serve::add` return `authorization_required`.
- Change preferences with `prefs::set`, never by reconnecting.
- Taildrive commands fail under the macOS GUI app, which manages Taildrive.
- `serve::add` targets must be a local port, a loopback URL, or an absolute
  path; `file::send` paths and `cert` output paths must be absolute.
- The worker does not run `tailscale ssh`, `nc`, or `web`.
- Policy, tag, route, user and DNS changes can cut devices off, the person's
  own included: run `policy::validate` and `policy::preview` first, pass
  `policy::set` the etag from `policy::get`, and undo with `policy::rollback`.
- No function returns a key (`keys::create` gives `secret://NAME`); `api::*` is for endpoints the typed functions miss. Egress proxies fail closed.
- Assigning a worker to a route restarts it, reaching only the engine and the route's proxies; it cannot be undone without another restart.
- A `refused:` answer is the operator's `node_guard`, an allow-list: final, for every caller.

## Functions

Node and session:

- `tailscale::status` — connectivity, node identity, health, Funnel allowed, peer counts, exit node in use, active routes.
- `tailscale::configuration` — non-secret worker settings plus the raw Serve configuration.
- `tailscale::connect` / `tailscale::disconnect` — `tailscale up` / `tailscale down`; connect returns a sign-in URL when the node needs a login.
- `tailscale::login` / `tailscale::logout` — start a sign-in (returns the browser URL) or expire the node key.
- `tailscale::version` — installed client version, optionally the latest upstream release.
- `tailscale::ip` — Tailscale IPs of this node or of a peer.
- `tailscale::netcheck` — UDP, IPv4/IPv6, NAT mapping, port mapping, preferred DERP and relay latencies.
- `tailscale::ping` — ping a peer at the Tailscale layer; each reply says DERP or direct.
- `tailscale::whois` — machine and user behind a Tailscale IP or a connection `serve` forwarded; with `capability`, what the tailnet policy grants that machine.
- `tailscale::dns::status` / `tailscale::dns::query` — MagicDNS and split-DNS configuration; resolve a name through the forwarder.

Peers and preferences:

- `tailscale::peers::list` — devices on the tailnet with IPs, OS, online state, tags, exit-node offers, relay, traffic counters.
- `tailscale::exit-node::list` / `tailscale::exit-node::suggest` / `tailscale::exit-node::set` — exit nodes on offer, the best one, and switching or clearing the one in use.
- `tailscale::prefs::get` / `tailscale::prefs::set` — read the node's preferences; change only the fields given (`tailscale set`).

Publishing:

- `tailscale::share` / `tailscale::share::stop` — publish or stop the iii Console on a port and path.
- `tailscale::serve::list` / `tailscale::serve::add` / `tailscale::serve::remove` — list every route; publish any local port, loopback URL, or directory; remove one route.
- `tailscale::serve::reset` — remove the routes this worker published, no others; needs `confirm=true`.

Files and certificates:

- `tailscale::file::targets` / `tailscale::file::send` / `tailscale::file::receive` — Taildrop: who accepts files, send files to a device, move inbox files into a directory.
- `tailscale::cert` — fetch a Let's Encrypt certificate and key for one of this node's MagicDNS domains.
- `tailscale::drive::list` / `tailscale::drive::share` / `tailscale::drive::unshare` — Taildrive directory shares.

Administration:

- `tailscale::lock::status` — tailnet lock state and this node's tailnet-lock key.
- `tailscale::accounts::list` / `tailscale::accounts::switch` — accounts signed in on this device; switch the active one.
- `tailscale::update` — update the client, or `dry_run=true` to see what would change.
- `tailscale::bugreport` — a shareable diagnostic identifier for Tailscale support.
- `tailscale::metrics` — client metrics in Prometheus text format.

Tailnet (admin API):

- `tailscale::devices::list` / `tailscale::devices::get` / `tailscale::devices::routes::list` — every device: owner, OS, tags, online, last seen, key expiry, routes and exit node.
- `tailscale::devices::authorize` / `tailscale::devices::delete` / `tailscale::devices::expire` / `tailscale::devices::rename` / `tailscale::devices::tags::set` / `tailscale::devices::ip::set` / `tailscale::devices::key-expiry::set` / `tailscale::devices::routes::set` — approve, remove or expire a device; change its name, tags, IPv4 or key expiry; enable its subnet routes or exit node.
- `tailscale::keys::list` / `tailscale::keys::get` / `tailscale::keys::create` / `tailscale::keys::delete` — auth keys and OAuth clients; a new value is stored, never returned.
- `tailscale::policy::get` / `tailscale::policy::validate` / `tailscale::policy::preview` / `tailscale::policy::set` / `tailscale::policy::rollback` — read the access policy, test a draft, see which rules match, save a validated one, undo the last save.
- `tailscale::dns::config::get` / `tailscale::dns::config::set` / `tailscale::tailnet::settings::get` / `tailscale::tailnet::settings::set` / `tailscale::users::list` / `tailscale::users::get` / `tailscale::users::approve` / `tailscale::users::suspend` / `tailscale::users::restore` / `tailscale::users::delete` / `tailscale::users::role::set` — the tailnet's DNS (nameservers, split DNS, MagicDNS), settings (approval, key duration, HTTPS) and users.
- `tailscale::api::get` / `tailscale::api::call` — any other admin API endpoint, with credentials withheld.
- `tailscale::egress::status` / `tailscale::egress::verify` / `tailscale::egress::use` — whether an egress route is up, its proxy, whether the worker holds its ports (`listening`) and why it last changed; the address its traffic leaves from, proven against `expect_addresses` or the exit node's public endpoints (`expected_by`; `ok` is false when nothing proves it, or when the address equals this machine's own `direct_address`, fetched over the same IP family; `direct_note` says why that is null); send it through one exit node by hand (refused for a routed caller, `caller_routed`). Refuse to send when `up` is false.
- `tailscale::egress::routes::list` / `tailscale::egress::routes::set` / `tailscale::egress::routes::remove` — every route with its proxy and state; create or change one (its auth key goes to secrets); take one out (refused while a worker uses it).
- `tailscale::egress::assignments::list` / `tailscale::egress::assignments::set` / `tailscale::egress::assignments::remove` — which route each worker's traffic leaves through (`on_down` `fail` or `direct`, exact `allow_direct` host:port exceptions), why an assignment cannot be followed (a route held back names its kept port), the way out its running launcher applied (`running`, `stale` when that launcher is gone), and which workers must never be routed; route a worker (it restarts); give it back to the host. `unavailable:` from `set` means no port can be handed out yet: retry later.
