# browser

A browser on the [iii engine](https://github.com/iii-hq/iii) bus: one shared
Chromium with tabs, a persistent profile (cookies, logins, storage) under
`data/browser`, tabs that survive restarts, and incognito tabs that save
nothing. Agents open a tab (a *session*), read the page as an
accessibility-tree outline, click and type against element refs, and read the
page's own console and network history back as data. The single most
important thing it gives you: "why is my dev server page blank?" becomes
answerable, because the page's console errors are one
`browser::console::read` away. The [ADE](https://github.com/iii-hq/workers/tree/main/ade)
worker adds the human window: a Chrome-style tab strip over a streaming
viewport (Chromium-pushed screencast frames), an address bar, developer tools
behind the menu, and click-to-pick elements into chat.

It also carries a native Rust scraping surface, `browser::*`: HTTP
and browser fetching, screenshots, persistent sessions and BFS crawling, plus
CSS/XPath/regex queries, element search and HTML→Markdown that run over any
HTML string with no browser at all. See
[Scraping and HTML parsing](#scraping-and-html-parsing-browser) below.

## In the console

An agent reads a page as an accessibility outline (`browser::snapshot`) while
you watch the live viewport and console feed:

<a href="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/snapshot.png">
  <img src="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/snapshot.png" alt="browser::snapshot rendered as an accessibility outline beside the live viewport" width="100%" />
</a>

`browser::screenshot` renders the captured image inline in the chat card:

<a href="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/screenshot.png">
  <img src="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/screenshot.png" alt="browser::screenshot rendered as an inline image in the chat card" width="100%" />
</a>

Pick mode highlights the element under the cursor and drops it into the chat
composer as an actionable ref:

<a href="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/pick.png">
  <img src="https://raw.githubusercontent.com/iii-hq/workers/main/browser/assets/pick.png" alt="pick mode highlighting an element and inserting it into the chat composer" width="100%" />
</a>

## In the iii app

The worker also publishes a native app, `browser::native-ui`: a bundle
built from [`native-ui/`](native-ui) by `build.rs` (next to the console UI),
embedded in the binary and served by its hash. The iii IDE app shows it as
the Browser app, on a phone, a tablet or the desktop: the tab list
(incognito tabs under their own header), the live page with touch (a tap
clicks, a drag scrolls, a long press is the page's menu) and the page's
keyboard, the address bar with back, forward and find, and console and
network cards that follow the page live. How a worker ships such an app is
in [`docs/sops/native-ui.md`](../docs/sops/native-ui.md).

The app drives the same tabs as the console, through what the worker gives
a native viewer (details in
[Live view for native viewers](#live-view-for-native-viewers)):

- a named viewer with a lease (`viewer_id`, `lease_ms`), renewed while the
  page is on screen, so a phone that goes away stops holding the tab;
- `scale`, the screen's density, so frames are sharp up to `frame_density`
  (default 2; the app asks for 1 on a metered network);
- `browser::resize` with `mobile: true` and `fit: true` at the size of its
  view: the page sees a phone (touch, an Android user agent) and fills it;
- `browser::act` for a person's own taps and drags (the worker draws
  nothing into the page; `ghost_cursor` is accepted and ignored).

## Tabs, sleep, and incognito

A session is a tab in the worker's browser. Tabs share one Chromium process
and one profile, so a login in one tab is a login in all of them, exactly as
in a browser. Regular tabs are saved to `<data_dir>/tabs.json` (url, title,
visited pages, back/forward stack) and come back after a worker restart.

- **Lifetime.** A tab stays open until `browser::sessions::stop`, or until
  the optional `ttl_ms` it was opened with elapses. The console opens tabs
  with no lifetime.
- **Sleep.** A tab nobody watches (no console viewer, no recording) or calls
  for `inactive_after_ms` (30 minutes by default) goes to sleep: its page is
  closed, the tab is kept and still listed (`active: false`). Any call on it,
  or selecting it in the console, opens the page again at the url it
  remembered; back/forward keep working from the tab's own stack. When the
  last live tab sleeps, Chromium quits and its profile is flushed to disk;
  the next tab launches it again. `max_sessions` caps *live* tabs: opening
  one more puts the least recently used unwatched tab to sleep first.
- **Incognito.** `browser::sessions::start` with `incognito: true` opens a
  PRIVATE tab in its own throwaway browser context: no shared cookies or
  logins, nothing written under `data_dir`, no history kept, not restored
  after a restart, and inactivity closes it for good instead of putting it
  to sleep. The console shows it in Chrome's dark private-window palette.
- **A private tab through a proxy.** An incognito tab can send its traffic
  through its own proxy while every other tab keeps the browser's network
  path: `browser::sessions::start` with `incognito: true` and
  `proxy: "socks5://127.0.0.1:1080"` (scheme `http`, `https`, `socks4` or
  `socks5`), plus an optional `proxy_bypass` in Chromium's bypass-list
  syntax. Use it to see a site from another network or region, or to keep
  one identity's traffic apart from the rest. The proxy is set on the tab's
  own filtered browser context, so popups use the same filter and route, and
  the context goes away with the tab. HTTP, HTTPS and WebSocket requests use
  the filter. It does not carry UDP; Chromium disables non-proxied WebRTC UDP
  instead of sending it directly. The context overrides Chromium's built-in
  loopback proxy bypass with `<-loopback>`, so loopback requests still reach
  the filter. A regular tab refuses `proxy` (regular tabs share one profile
  and one network path). A caller must be in `proxy_callers`, and the proxy
  must also be in `allowed_proxies`; both lists are empty by default. Proxies
  with logins and proxy URLs containing user names or passwords are refused
  because calls are traced. `proxy_bypass` skips the upstream proxy for
  matching hosts while the filter still checks and dials the destination.
  Chromium engine only.
- **Clearing data.** `browser::clear-data` clears the *site* a tab is on
  (its cookies, its storage, the shared cache) — the ⋮ menu's "Clear cookies
  and site data". `browser::clear-browser-data` (Settings → Clear browser
  data) closes every page, quits Chromium, and deletes the whole profile and
  downloads; tabs stay and reopen signed out.
- **Loading like a browser.** A page that fails to load (a network error, an
  empty HTTP error response such as x.com's 400 to unknown clients) leaves
  Chromium's error page in the tab and is *reported* in `navigate`'s
  `ok`/`error`, not thrown. An `https://` url on localhost, `*.localhost`, or
  a loopback/private address whose TLS handshake fails (a plain dev server)
  is retried over `http://`, like an address bar does; public hosts never
  downgrade. Pages see a plain Chrome user agent, never `HeadlessChrome`.
- **Live view.** Every tab renders in its own headless window (a window
  shows only its active tab, so tabs sharing one would freeze), and the
  console gets frames at up to 30 fps, latest frame first, whatever the bus
  latency. Native viewers (the iii app) hold the view through a lease and
  can ask for sharper frames and a real phone page; see
  [Live view for native viewers](#live-view-for-native-viewers).

## Host network filtering

### Connect sign-in exception

**host_exceptions** grants a named worker a narrow path on a protected hub
origin. For example:

~~~yaml
host_exceptions:
  connect:
    - "https://hub.example.com:3111/connect/"
~~~

An entry names one exact scheme, host, port and non-root path prefix ending
in /. Hosts, ports and wildcards alone are refused. **connect** must pass the
same configured entry in browser::sessions::start:

~~~json
{
  "url": "https://hub.example.com:3111/connect/start",
  "allow": ["https://hub.example.com:3111/connect/"]
}
~~~

The browser pauses requests in that tab, resolves the listed host with the
filter's resolver, accepts only an address assigned to this machine (or
loopback when the exception itself names `localhost` or a loopback IP), and
dials that checked address. A DNS answer elsewhere is refused. Redirects
return to Chromium, where each next path is checked and resolved again.
Requests outside the listed prefix, other ports, and WebSockets are not
fulfilled by the worker; the existing host filter still refuses them when
they target a protected hub address. Request bodies are capped at 1 MiB,
response bodies at 2 MiB, and each fetch at 8 seconds.

An exception tab is owned by the worker that started it and cannot be
attached to. It can use the regular shared profile, which is the default, so
the person's existing sign-ins work; incognito: true remains available.
The tab itself is kept in memory only. Stopping it closes that tab and keeps
the shared profile and its cookies.

An exception tab's session and tab lists, events, network history, titles,
errors and logs expose only scheme://host:port; paths, queries and
fragments are removed. Invocation traces omit payloads so the URL passed to
sessions::start does not put a callback code in the trace.

When allow is present, the invocation caller must be listed in
host_exceptions, and every entry must exactly match that caller's list.
The refused-call errors are:

- per-tab host exceptions require the invocation caller to be listed in `host_exceptions`
- allow entry is not listed for the invocation caller in `host_exceptions`

### Migration from earlier browser versions

`block_host_networks` now defaults to `true`, so interactive Chromium refuses
protected address ranges, directly connected networks, and this machine's
interface addresses.
`allow_host_networks` is the exact `host:port` exception for an
operator-controlled stand-in. Per-tab proxies now require both the caller's
exact worker name in `proxy_callers` and the proxy in `allowed_proxies`; both
lists default to empty. `browser::sessions::attach` remains opt-in through
`allow_attach: true`, and the host filter also refuses it. Lightpanda and
Obscura are refused while the filter is on. Scrapling's locally launched raw
Chromium now goes through the filter in safe mode, in addition to its own
address checks; remote `cdp_url` cannot be filtered and is refused while host
filtering or a route resolver is enabled.

To allow the destinations newly blocked for Chromium, set
`block_host_networks: false`. To use Lightpanda, Obscura, attach, or remote
`cdp_url`, also set `route_resolver: null`; attach additionally needs
`allow_attach: true`. For per-tab proxies, list each allowed caller and proxy
explicitly. Scrapling's local raw Chromium always runs confined behind its own
filter, in every mode and with host blocking off. Its remote `cdp_url` path
requires `scrapling.security_mode: compat` on a supported certified build,
along with `block_host_networks: false` and `route_resolver: null`.

### Require network isolation

Set `require_network_isolation: true` to allow only browsers the worker
launches in its private network namespace. The default is `false`. Local
Chromium always requires its namespace, regardless of this setting.

When required, the worker refuses to launch or reuse Lightpanda and Obscura,
including automatic and explicit Obscura installation. It refuses
`browser::sessions::attach`, `browser::tabs::list` and Scrapling remote
`cdp_url`, even in compat mode. Neither `allow_attach: true` nor disabling
host blocking and route resolution overrides this rule. There is no fallback
to another engine. Set `engine: chromium` and `allow_attach: false`.

For a refused engine, `browser::doctor` reports `ok: false`. Both doctor and
`browser::chromium::status` give the reason in `network_confinement.reason`,
for example `isolation required: obscura is refused`. A configuration reload
blocks further use of unconfined browsers. Stop existing sessions to close
their processes or release attached tabs.

### What the filter does

Every interactive Chromium page uses a loopback-only HTTP/CONNECT filter,
including tabs the person opens from the iii console, regular tabs, incognito
tabs without their own proxy, and incognito tabs routed through an
operator-approved proxy. With `block_host_networks: true`, the filter refuses
RFC1918 IPv4, carrier-grade NAT (`100.64.0.0/10`), IPv6 unique-local
(`fc00::/7`), loopback, all of `0.0.0.0/8`, link-local, IETF protocol
assignments (`192.0.0.0/24`), 6to4 (`2002::/16`), Teredo (`2001::/32`), and
local-use NAT64 (`64:ff9b:1::/48`). The same IPv4 checks apply to IPv4 embedded
in IPv6-mapped, IPv4-compatible, and well-known NAT64 (`64:ff9b::/96`)
addresses. The IETF protocol-assignment and local-use NAT64 ranges remain
blocked when `block_host_networks` is off.

The Chromium launcher, for interactive tabs and for Scrapling's local raw
browser alike, also requires Linux on x86-64, aarch64, or riscv64, an
unprivileged worker process with no effective or permitted capabilities, and
user namespaces enabled. `netns-run` refuses root and capable callers and fails
closed when the kernel or its security profile blocks namespace creation. No
setting or environment variable starts Chromium without the namespace; the
worker's `allow_unsandboxed_chromium` setting does not override these
requirements. `browser::doctor.ok` is false when the worker can already see a
missing Linux, privilege, or user-namespace prerequisite, including
`kernel.apparmor_restrict_unprivileged_userns=1` for a worker that runs
unconfined; it cannot preflight a container's seccomp policy or an AppArmor
profile of its own, so launch may still be refused there. After a refused
launch, `browser::doctor` and `browser::chromium::status` say why in
`network_confinement.reason`: `namespace creation refused: <step>: <detail>`
when netns-run could not make the namespace, `namespace not loopback-only:
<reason>` when it was made but had more than loopback, or the filter or gate
step that failed. Host paths are left out of the detail. A new launch checks
these steps again. The Chromium sandbox setting is reported separately in
`browser::chromium::status` as `sandboxed`.

The namespace replaces `/run`, `/tmp`, `/var/tmp` and `/dev/shm` with empty
private folders, so everything Chromium shares with the worker lives under the
worker's `data_dir`: the profile, downloads, incognito downloads and upload
staging (`<data_dir>/tmp`, mode `0700`) and Scrapling's throwaway profiles.
A `data_dir` under one of those folders is refused.

The filter also refuses every directly connected prefix derived from each
interface's address and netmask. A router or NAS in a global IPv6 `/64` is
therefore refused too. Point-to-point `/32` and `/128` masks cover only the
interface address; an all-zero `/0` mask is treated as a default route and is
not used as an on-link prefix. Interface addresses and prefixes are read
again for every request. When that read fails, the request is refused and an
approval card marks the destination as unchecked.

An on-link prefix does not include a routed network behind the router. Add
those prefixes to `block_networks`, for example `2001:db8:ab00::/56` when the
router delegates a `/56` containing additional `/64` networks. `block_networks`
accepts IPv4 and IPv6 CIDRs and is empty by default. Its entries remain blocked
even when `block_host_networks` is off. On-link prefixes do not apply to
Connect hub exceptions: those are already limited to addresses assigned to
this host (or explicitly permitted loopback). `block_networks` still refuses
every matching hub address.

The IPv6 transition ranges 6to4 (`2002::/16`) and Teredo (`2001::/32`) are
refused whole, since they embed an IPv4 address a relay may reach.

Not covered: an operator-specific NAT64 prefix (RFC 6052) cannot be known in
advance and is not decoded. It matters on a host whose network routes such a
prefix to a NAT64 gateway: a page can then name a private IPv4 address inside
that prefix as a literal IPv6 address, with or without DNS64. On such a host,
add that prefix to `block_networks` or refuse it in the host firewall.

The filter resolves the destination itself and checks every answer before it
selects a direct route or chains to an upstream proxy. A direct connection
tries the checked addresses in resolver order, so an unreachable IPv6 answer
can fall through to a reachable IPv4 answer. An upstream receives only the
first checked address: the worker cannot test a remote proxy's route to each
answer, so it sends one deterministic checked IP rather than retrying a remote
destination. HTTPS uses an IP-based CONNECT target, SOCKS receives that IP,
and a plain HTTP proxy gets an IP authority while the original `Host` header
is preserved. The proxy never resolves the destination again. The
proxy's own address is a separate hop and can be loopback, such as the local
proxy Chromium uses. The tab's `proxy_bypass` only selects direct versus
upstream routing inside the filter.

An `allow_host_networks` entry written as a name trusts DNS for that name; an
entry written as an IP literal pins that IP. A fake-IP TUN can map an
allowed-looking answer to a private destination after the address check; list
the translated prefix in `block_networks` when the host uses such a TUN. A
router's public IPv4 address can also hairpin through NAT to the router itself,
which an address-only check cannot detect. `localhost` in a `host_exceptions`
rule is a name, and the exception may resolve it to loopback.

The browser process passes `--proxy-bypass-list=<-loopback>`, `--disable-quic`,
and `--force-webrtc-ip-handling-policy=disable_non_proxied_udp`. The HTTP
filter does not transport UDP. These switches are passed even when
`block_host_networks` is false; turning off address blocking does not change
the HTTP route. The flags are passed in `browser/src/session.rs` by
`build_browser_config`. The worker accepts a discovered system Chromium or
the Stable Chrome for Testing build selected by the live manifest in
`browser/src/chromium/install.rs`, unless a version pin is configured below.
The namespace handshake uses a short Unix socket at `$HOME/.iii-gate.XXXXXX/s`.
Its directory is created with mode `0700`; this keeps the socket path below
Unix's 108-byte pathname limit even when the browser profile is long. The
launcher masks `/run`, `/tmp` and `/dev/shm`, so the socket cannot live in those
locations, and a `$HOME` under one is refused. Starting Chromium also refuses an
unset, invalid, differently owned, or group- or other-writable `$HOME`. The
gate reads a report only from a process the kernel says runs as the worker's
uid and descends from the launcher this launch spawned (`SO_PEERCRED`); any
other connection is closed unread. A process crash can leave the private gate
directory behind. The worker records each gate in its data directory
(`gate-dir`, and `gate-dir.<id>` per Scrapling launch); the next start and
`browser::doctor` remove a recorded directory only when it is still private,
contains only the gate socket, no socket is bound there (read from
`/proc/net/unix`, never by connecting) and no launch of this worker holds it;
otherwise `browser::doctor` reports the path and leaves it in place.

The launcher dies with the worker: it watches the worker process (a pidfd)
and kills itself when the worker exits, however it exits, and netns-run's own
processes die with it.

The real-Chromium integration tests check that the aggregate filter-refusal
increase equals the number of protected-range redirect attempts. They also
verify that page navigation and `fetch` using loopback and link-local URL
spellings reach the filter without reaching direct listeners, and require
WebTransport to reject without delivering UDP datagrams to IPv4 loopback or a
non-loopback IPv4 interface address. Each test prints the executable path and
exact version it used. These results prove only the version printed by that
run; rerun the tests after changing the installed Chromium build. They do not
use Alt-Svc to advertise HTTP/3, so HTTP/3 through Alt-Svc is not established by
these tests.

On Linux x86-64 with Chrome for Testing 158.0.8127.107, the link-local alias
listener test observed zero direct connections to the protected destination; navigation
attempts increased the filter's refusal count by three, and a page `fetch`
increased it by one. In that tested build, link-local requests reached the
filter and were refused instead of bypassing it. This result is version-specific.

For Linux interface enumeration, `if-addrs 0.13.4` (the version in
`Cargo.lock`) uses `getifaddrs_posix::get_if_addrs` in
`if-addrs/src/lib.rs`; it walks the returned entries and does not filter
`IFF_UP` or temporary IPv6 flags. It therefore reports down-interface and
temporary IPv6 addresses when the operating system returns them. Whether
Linux exposes a particular address in that call depends on the machine's
current interface state.

Hub requests pin their resolved address with `reqwest 0.12.28`
(`Cargo.lock`), using `ClientBuilder::resolve_to_addrs` in
`reqwest/src/async_impl/client.rs`. That method stores the supplied addresses
as a DNS override for the name, so the request keeps the original host while
dialing the checked address. The checked-address fallback for direct routes
and the first-checked-address choice for upstream proxies are implemented in
`browser/src/network_filter.rs`.

Because a local process can already reach the destinations the filter permits
directly, the filter has no token; it binds only to loopback. Its Chromium
transport flags do not replace the address checks or the host firewall.

`block_host_networks` defaults to `true`. To open a LAN or tailnet destination
on purpose, add its exact `host:port` to `allow_host_networks`; it does not
allow another port on that host. For example, the documentation-only
addresses `192.0.2.25:8080` and `[2001:db8::25]:8080` show the IPv4 and IPv6
forms. Replace them with the destination you intend to allow. An exception
permits that exact destination only on a direct filter route; the filter
refuses to send it through an upstream proxy. Scrapling safe mode also checks
its own destinations independently, so this interactive exception does not
widen its policy. Keep exceptions narrow. `allowed_schemes` remains an
independent navigation gate. It defaults to `http` and `https`; add `file`
explicitly only when callers should be able to open any path this process can
read.

The other interactive engines cannot be forced through this Chromium filter.
With the default host filter enabled, Lightpanda and Obscura sessions are
refused, and `browser::sessions::attach` cannot adopt an external browser. To
use those paths, set `block_host_networks: false` and `route_resolver: null`
only when direct browser networking is intentional; use Chromium when the
filter is required. `browser::sessions::attach` still requires
`allow_attach: true`. Scrapling's local raw Chromium runs in its own
loopback-only namespace with the filter as its only way out (and keeps its
separate safe-mode address checks); raw `cdp_url` is refused while host
filtering or a route resolver is enabled. Remote CDP also requires
`scrapling.security_mode: compat` on a supported build. An authenticated
Scrapling proxy cannot be chained through the filter, so a local Scrapling
browser refuses one.

`route_resolver` optionally chooses the filter's route for each host without
an upstream proxy. It is called with `{ "host": "…" }` and must return
`{ "via": "engine" }`,
`{ "via": "route", "route": "…", "proxy": "…" }`, or
`{ "via": "refused", "route": "…", "reason": "…" }`. A route proxy must
also appear in `allowed_proxies`. Answers are cached for at most five seconds;
call failures, timeouts, malformed answers, and failed proxy connections do
not fall back to the engine route.

## Install

```bash
iii call compose::add worker=browser
```

`iii call compose::add` resolves the worker and its dependencies, writes
exact declarations to `worker-compose.yaml`, and reconciles the Compose
project. By default the worker drives a Chromium/Chrome already installed on
the machine; point `executable` at a specific binary if auto-detection picks
the wrong one.

### No Chrome on the machine?

The worker can download its own Chromium. In the ADE, the setup wizard shows
a **Browser** step with a **Download Chromium** button whenever the browser
worker is installed and no Chromium is found (Set up the harness → Browser).
From anywhere else:

```bash
iii call browser::chromium::status        # what is found, and where it looked
iii call browser::chromium::install       # returns { job_id, status } at once
```

`browser::chromium::install` downloads the Stable
[Chrome for Testing](https://googlechromelabs.github.io/chrome-for-testing/)
build for this platform (linux64, linux-arm64, mac-arm64, mac-x64, win64; about 200 MB)
and keeps it in `${XDG_CACHE_HOME:-~/.cache}/iii/browser/chrome/<version>/`
(`III_BROWSER_CACHE_DIR` replaces `~/.cache/iii/browser`), with
`current.json` naming the version in use. The job runs in the background:
it fetches the version manifest, streams the zip to a `.partial` file,
unpacks it into a staging folder, runs the binary with `--version`, then
moves it into place in one rename, so a failed or interrupted install never
leaves a half-installed browser behind. One job runs per worker (a second
call returns the running job) and a lock file in the cache keeps two workers
sharing it apart. Progress arrives as calls of
`browser::on-chromium-install-progress` (observe it) and in
`browser::chromium::status` (`job`). On Linux, a machine
missing Chromium's shared libraries fails at the `--version` step with a
`hint` listing the Debian packages to install. When a Chromium is already
found it does nothing unless `force: true`. Agents need approval to call it;
`browser::chromium::status` is read-only and auto-allowed.

By default the install follows the live Stable channel manifest and is not
version-pinned. To reproduce a specific build, set the operator configuration
fields `chromium_version` and `chromium_sha256`. The version must be dotted
digits, such as `141.0.7390.54`. The hash must be 64 lowercase hexadecimal
characters and must match the Chrome for Testing ZIP for this host's platform.
Chrome for Testing's manifests provide download URLs but no digests, so the
operator supplies the archive hash. With a version set, install reads
`known-good-versions-with-downloads.json`, refuses a missing version or
platform, and refuses to download without the hash or when the archive digest
differs. `force: true` fetches and reinstalls the same pinned version. With
both fields empty, install keeps using the latest Stable behavior. The status
response reports the configured version pin beside the version of the
executable currently selected by the resolver; a system Chromium may still
take precedence over the managed download.

Set `BROWSER_TEST_CHROMIUM` to an absolute Chromium executable path to run the
real-browser integration tests against a chosen build. After installing or
changing Chromium, run the filter integration tests again and keep the printed
version line with the result. The tests keep each run's data directory, home
and pages under Cargo's target directory (`CARGO_TARGET_TMPDIR`), outside the
folders Chromium's namespace hides, so they need no `TMPDIR`; the proof job
runs them with it unset.

Which binary launches is decided by one resolver, shared by sessions,
`browser::doctor`, `browser::chromium::status` and the scraping browser
tiers. First hit wins:

1. the config `executable` (when set, nothing else is tried);
2. the `CHROME` environment variable;
3. a system install — `chrome`, `google-chrome(-stable)`, `chromium(-browser)`,
   `msedge`/`microsoft-edge` on `PATH`, then the usual install locations;
4. the downloaded copy (`current.json`);
5. the newest Playwright (`ms-playwright/chromium-*`), then Puppeteer
   (`~/.cache/puppeteer/chrome/*`), Chromium already on the machine.

A Chrome you install yourself later therefore wins over the download without
anything being removed.

Chromium needs a working sandbox. If Linux blocks user namespaces for a
cached browser, the worker refuses to launch it and explains how to restore
the sandbox. Install your distribution's Chromium or allow unprivileged
user namespaces. The doctor reports this condition. In Chromium status,
`sandboxed` is absent when the launch would be refused.

`allow_unsandboxed_chromium` defaults to false. Turning it on permits a
fallback without a sandbox for interactive and local Scrapling launches
only when the sandbox is unavailable. This weakens isolation for all sites
opened by those processes. Keep it off for signed-in sessions. Restart
existing browsers when changing the setting. Linux root requires the same opt-in for every executable. Prefer running
as a non-root user.

Chromium status reports whether this build supports Scrapling compatibility
mode in `scrapling_compat_supported`. Safe mode rejects all `extra_flags`.
Compatibility mode accepts only `--hide-scrollbars`, `--mute-audio`,
`--no-pings`, `--disable-webgl` and `--disable-webgl2`, without values.

When nothing is found, session calls fail with an
error that starts with `chromium_missing:` and says how to fix it; the ADE
recognises the marker and offers the install.

### Engines

Interactive sessions run on one of three engines, all driven over the Chrome
DevTools Protocol, so the `browser::*` functions are the same code path:

| `engine` | What it needs | What you get |
|---|---|---|
| `chromium` (default) | Chrome, Chromium, or Edge installed | Everything: live view, real screenshots, pick mode, styles, downloads, `headless: false` |
| `lightpanda` | The [Lightpanda](https://lightpanda.io) binary (`lightpanda` on PATH, or `executable`) | DOM + JavaScript without rendering: navigate, snapshot, act, evaluate/execute, console and network capture, cookies, history, dom::read |
| `obscura` | The [Obscura](https://github.com/h4ckf0r0day/obscura) binary (`obscura` on PATH, `executable`, or installed by the worker) | Lightpanda's DOM surface plus its own renderer: real screenshots and the live view (screencast) |

Lightpanda is a headless browser written in Zig (V8 for JavaScript, its own
DOM, libcurl for HTTP) that drops the rendering engine on purpose: a single
binary, sub-100 ms start, around a tenth of Chrome's memory. The worker
spawns `lightpanda serve` on a loopback port the first time a tab needs a
page and ends it when the last live tab sleeps, the same lifecycle as the
Chromium process; cookies persist through `data_dir/lightpanda/cookies.json`
(written when the process exits). Element geometry is synthetic but
consistent, so clicking by `ref` works, and the accessibility tree names
controls from their contents.

What it cannot do, because nothing is laid out or painted: there is no
screencast, so the console's live viewport and the corner preview show a
`browser::screenshot` instead (Lightpanda renders that as a text-only PNG),
re-taken when the tab navigates or updates rather than on a timer; pick mode (`Overlay`), `browser::styles::read` (`CSS`), `clear-data`'s
per-origin storage wipe, and recording are unavailable; `file://` pages are
refused ("UnsupportedProtocol"); `headful: true` and
`browser::sessions::attach` are Chromium only. `browser::doctor` reports the
configured engine and the binary it resolved.

```bash
brew install lightpanda-io/browser/lightpanda
# or the nightly binary: https://github.com/lightpanda-io/browser/releases/tag/nightly
```

Then set `engine: lightpanda` in the browser configuration (Settings →
browser → Launch).

Obscura is a headless browser written in Rust (V8 for JavaScript, its own
DOM, CSS layout and paint). Like Lightpanda it is one binary the worker
spawns as `obscura serve` on a loopback port, with the same lifecycle; its
cookies persist in `data_dir/obscura/cookies.json` (its `--storage-dir`).
Unlike Lightpanda it lays out and paints, so `browser::screenshot` returns a
real jpeg or png and the live viewport streams a screencast. The worker
starts it with `--allow-private-network` (Obscura blocks loopback and
private addresses by default) so a dev server on localhost loads; the
worker's own scheme allowlist and origin policies still gate every
navigation. Stealth mode is never turned on.

What differs from Chromium: rendering is an independent engine, so long-tail
CSS, some web APIs, media playback and font rasterization can differ (CJK
text needs fonts it can find); phone emulation only resizes the viewport (no
touch or mobile user agent); `file://` pages are refused; `headful: true`
and `browser::sessions::attach` are Chromium only.

Set `engine: obscura` in the browser configuration and you are done: when
no `executable` is configured and no `obscura` is on PATH, the first tab's
launch downloads the pinned release (Obscura 0.2.8, about 70 MB, for
linux x86-64/arm64, macOS x86-64/arm64 and Windows x86-64) into
`${XDG_CACHE_HOME:-~/.cache}/iii/browser/obscura/<version>/`, refuses it
unless its sha256 matches the digest pinned in the worker, and runs it.
That first launch waits for the download. To fetch it ahead of time:

```bash
iii call browser::obscura::install --timeout-ms 300000   # { status, path, version }
```

An `obscura` on PATH or a configured `executable` always wins over the
downloaded copy.

## Quickstart

Start a session, read the page, act on it, then read the console:

```rust
use iii_sdk::{register_worker, CallRequest, InitOptions};
use serde_json::json;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let iii = register_worker("ws://localhost:49134", InitOptions::default());

    let started = iii.call(CallRequest {
        function_id: "browser::sessions::start".into(),
        payload: json!({ "url": "http://localhost:3000" }),
        action: None,
        timeout_ms: Some(30_000),
    }).await?;
    let session_id = started["session_id"].as_str().unwrap();

    // The page as text: an a11y outline with [ref=eN] handles.
    let snapshot = iii.call(CallRequest {
        function_id: "browser::snapshot".into(),
        payload: json!({ "session_id": session_id }),
        action: None,
        timeout_ms: Some(15_000),
    }).await?;
    println!("{}", snapshot["tree"].as_str().unwrap());

    // What did the page log? Errors only, no dump.
    let console = iii.call(CallRequest {
        function_id: "browser::console::read".into(),
        payload: json!({ "session_id": session_id, "level": "error" }),
        action: None,
        timeout_ms: Some(10_000),
    }).await?;
    println!("{console:#}");
    Ok(())
}
```

The rest of the surface: `browser::elements` (visible controls as an
indexed table with `n` refs, plus the visible text, from one read),
`browser::run` (reach a goal in one call: the optional judge worker picks
each click/type/select/scroll from the table, text comes from the caller's
`inputs`; without a judge it returns `judge_unavailable` and the table),
`browser::act` (click/hover/type/select/press/scroll by ref or coordinates,
left/right/middle and double-click; ref targets are scrolled into view and
refused when disabled, hidden or covered; typing into a field by ref replaces
its value; `scroll` takes `delta_y` down and `delta_x` sideways), `browser::evaluate`
(JS expression), `browser::screenshot` (viewable JPEG), `browser::history`
(back/forward/reload, surviving sleep and restarts), `browser::history::list`
(visited pages for a history panel), `browser::find-in-page` (find bar:
highlight matches, step next/previous), `browser::zoom` (page zoom
50-200 %), `browser::pdf` (print the page to a PDF), `browser::downloads::list`
/ `browser::download` / `browser::download::remove` (files the tab
downloaded), `browser::clear-data` (this site's cookies, storage, and the
cache), `browser::clear-browser-data` (the whole profile), `browser::resize`
(live viewport size / device presets; `mobile: true` emulates a phone),
`browser::cookies::list` / `set` /
`clear` (import a cookie file; clear is per site), `browser::network::read`
(requests + failures), `browser::dom::read` (DOM tree with refs),
`browser::styles::read` / `browser::styles::write` (computed styles + live
inline edits, the design panel backing), and `browser::sessions::list` /
`browser::sessions::stop`. Function ids and schemas live in the code and
`iii call engine::workers::info name=browser`.

`browser::cookies::list` returns cookie values and `browser::cookies::set`
takes them. Cookie values are credentials (a logged-in session, an attached
profile's logins), so both functions are registered with `observable: false`:
observing either fails with `NOT_OBSERVABLE`.

File transfer functions:

| Function | Purpose |
|---|---|
| `browser::downloads::list` | List files the session downloaded |
| `browser::download` | Read one recorded download as base64 |
| `browser::download::remove` | Delete and forget one recorded download |
| `browser::upload` | Attach up to eight base64 files to exactly one `input[type=file]` selected by CSS |

Beyond single actions: `browser::execute` runs a multi-step async script in
the page — top-level await, `log(...)`, `sleep(ms)`, `waitFor(selector)`, and
a `state` object that persists across execute calls for the session — so one
call replaces a chain of act/evaluate round-trips. `browser::snapshot`
accepts `diff: true` to return only what changed since the previous
snapshot, and reports the document `generation` its refs belong to (ref
names are unique per snapshot and fail closed when stale, never resolving to
a different element). `browser::sessions::start` accepts `read_only: true`
for inspection-only sessions where act/evaluate/execute/styles::write are
rejected. `browser::doctor` reports the environment — detected Chromium,
where it came from (`chromium_source`), version, capacity — with an
`enable_how` string for anything degraded. `browser::chromium::status` and
`browser::chromium::install` find and fetch Chromium (see
[No Chrome on the machine?](#no-chrome-on-the-machine)).

`browser::sessions::attach` attaches a session to an already-running browser
over CDP (start Chrome with `--remote-debugging-port`) instead of launching
one, so it reaches the real profile with its logins and extensions. It opens
a fresh tab the session owns, or adopts an existing tab by URL substring and
releases it untouched on stop; `browser::tabs::list` enumerates a running
browser's tabs. Attach reaches logged-in state, so it is off unless
`allow_attach` is set in config, and adoption is exclusive per tab.

`browser::handoff` pauses a session for a step only a human can do (CAPTCHA,
2FA, payment): it mounts an in-page continue banner and blocks the call until
the human clicks it, a `browser::handoff::confirm` call resolves it, or the
timeout elapses, calling `browser::on-handoff-requested` for the console to
surface (and `browser::on-handoff-resolved` once it ends). Human acknowledgment is not proof, so the caller verifies the
expected page state after it returns.

`browser::recording::start` / `browser::recording::stop` capture a session's
live viewport to a webm or mp4 file by piping the screencast through ffmpeg
(turning screencast on if needed); stop returns the path, duration, and
frame count. Nothing is injected into the page for the viewer: the live
viewport shows the page exactly as it draws itself.
`browser::doctor` reports whether ffmpeg (recording) and attach mode are
available.

When the approval gate holds an agent call, its card shows a one-line summary
of the destination or control. Summaries omit cookie values, passwords, typed
values for sensitive fields, and proxy credentials.

## Scraping and HTML parsing (`browser::*`)

The worker also ships a native Rust port of the [Scrapling](https://github.com/D4Vinci/Scrapling)
surface: 19 functions covering HTTP and browser fetching, screenshots,
persistent sessions, crawling, and — the part that needs no browser at all —
parsing HTML you already have.

Start with the parse functions: they work on any HTML string with no browser
or network. Adaptive CSS/XPath/extract calls are the exception to statelessness:
they persist relocation identities in the configured SQLite database. They pair naturally with the session functions above
(navigate, read the page, then parse it), but they don't need one.

```bash
iii call browser::css --json '{
  "html": "<ul><li><a class=\"product\" href=\"/sku/1\">Widget</a></li><li><a class=\"product\" href=\"/sku/2\">Gadget</a></li></ul>",
  "query": "a.product",
  "attr": "href",
  "first": true
}'
# → { "result": "/sku/1" }
```

`first` defaults to `false`, in which case `result` is an array of every match
instead of just the first.

```bash
iii call browser::extract --json '{
  "html": "<div class=\"card\"><h3>Widget</h3><span class=\"price\">$19.99</span><a href=\"/sku/1\">buy</a></div>",
  "selectors": [
    { "name": "title", "css": "h3" },
    { "name": "price", "css": ".price" },
    { "name": "url", "css": "a", "attr": "href" }
  ]
}'
# → { "extracted": { "title": "Widget", "price": "$19.99", "url": "/sku/1" } }
```

The 10 parse functions: `extract`, `css`, `xpath`, `regex`, `find`,
`find-by-text`, `find-by-regex`, `find-similar`, `describe`, `to-markdown`.
Non-adaptive parsing has no operator-tunable defaults. The fixed limit,
`find` / `find-by-text` / `find-by-regex` capping
at 100 items per call (`limit` clamps to `[0, 100]`), mirrors the python
worker's hardcoded cap.

### Fetching, sessions and crawl

Nine more functions go out to the network (plus `browser::crawl::items`,
which reads back what a crawl retained). They share one response envelope —
`{status, url, headers, cookies, encoding}` plus, on request, `extracted`
(from `selectors`), `content`+`format` (`markdown`/`text`) and `html` — so the
parse layer above is reachable inline, without a second call.

Three fetch tiers, cheapest first; escalate only when the cheaper one fails:

| | engine | use when |
|---|---|---|
| `fetch` | safe: reqwest/rustls; compat: frozen curl-impersonate | static pages, APIs — no browser, fastest |
| `dynamic-fetch` | frozen Chrome over raw CDP | the page needs JavaScript to render |
| `stealthy-fetch` | frozen Chrome with the Patchright command/launch sequence | the site sniffs for automation |

```bash
iii call browser::fetch --json '{
  "url": "https://example.com/",
  "selectors": [{ "name": "title", "css": "h1" }],
  "format": "text"
}'
# → { "status": 200, "url": "...", "extracted": { "title": "Example Domain" }, ... }
```

All three take a single `url` or a bulk `urls` list (bulk returns
`{results: [...]}`, where a failed URL contributes `{url, error}` instead of
sinking the batch). `dynamic-fetch` and `stealthy-fetch` additionally accept
`wait_selector` (+ `wait_selector_state`), `network_idle`, and `wait`.

`browser::screenshot-url` captures a page as image content blocks the console renders
inline — downscaled to 1024px wide and split into at most six 1536px tiles,
with the caption saying so when a page is taller than that.

`session-open` / `session-fetch` / `session-close` / `session-list` keep state
in a private Scrapling registry. HTTP sessions retain one cookie jar/transport;
dynamic and stealthy sessions retain one browser process and context. All use
UUID4 hex ids and serialize requests FIFO per session. They never appear in
`browser::sessions::list`, and interactive ids are not accepted. One-shot
browser calls get a fresh process/profile; retries get a fresh page in that
process. Compat mode supports request proxies, remote `cdp_url`, and
`solve_cloudflare` on stealthy calls.

`crawl` walks links breadth-first from `start_urls`, extracting per page. It
stays on the seed domain by default (`www.` folded), strips URL fragments when
deduping, and stops at `max_pages` (20) or `max_depth` (2). The RPC response carries
`stats` and only a ≤10-item sample; `crawl: { id, items_function,
function_id, retained, dropped_events }` says where the rest is:

- **All items, after the call:** `browser::crawl::items { crawl_id, after?,
  limit? }` pages through every retained item in crawl order (`seq` 1..n,
  `next_after` to continue, ≤100 per page). Retention is worker-owned and
  in memory: the last 32 crawls, for 1 h after they finish, 32 MiB per crawl
  and 128 MiB in total, not across worker restarts. A crawl that hit a cap
  reports `retained` below `stats.crawled` and the read says `truncated`.
- **Live, while it runs:** observe `browser::on-crawl-item` with args
  `{ crawl_id }` and await the observer's `ready()` *before* calling
  `browser::crawl { crawl_id }`. Each target receives `{ crawl_id, event:
  "item", seq, item, truncated }` per page, in `seq` order, then one
  `{ event: "done", seq: n+1, stats, retained, dropped_events }`. Event items
  cut page content to 64 KiB (`truncated: true`); the full item is in
  `browser::crawl::items`. The crawl calls `browser::on-crawl-item` for every
  event and awaits the call, which returns `null` once every matching target
  answered or timed out (5 s each), so a slow consumer slows the crawl. A
  call that fails is counted in `dropped_events`; a consumer reads any `seq`
  it missed back with `browser::crawl::items`.

`crawl_id` is optional (default: a random id) and must not name a crawl that
is still running. The legacy `group_id` input works as the crawl id.
`stream_name` is deprecated and ignored: the crawl writes to no stream, the
call succeeds, and the response gains a `warnings` entry.
`stream: { name, group_id }` is still echoed for older callers; read
`crawl.id` instead. The crawl works on an engine without any stream worker.

**These functions take a caller-supplied URL, so they are an SSRF surface.**
Safe mode rejects caller proxies and checks every connection against private,
loopback, link-local (including cloud metadata), CGNAT, multicast and reserved
ranges. Set `browser.scrapling.allow_loopback: true` to scrape a local dev
server; every other private range stays blocked. Compat mode intentionally
reproduces the Python wrapper's unrestricted network behavior and should be
enabled only for trusted calls. All nine functions remain at the
`needs_approval` default in `iii-permissions.yaml`, unlike the ten parse
functions.

The guarantee differs by tier, and the difference is worth knowing:

- **`fetch` (HTTP) — checked before every hop.** Redirects are followed by
  hand precisely so each hop is validated *before* the request is made, and
  each connection is pinned to the address that was validated, closing the DNS
  rebinding window between check and connect. `Authorization` and `Cookie` are
  dropped on a cross-origin redirect, as curl has done since CVE-2018-1000007.
- **Browser tiers — checked at the socket boundary.** Safe-mode Chrome is
  forced through an in-process HTTP/CONNECT gate. The gate resolves, checks,
  and pins every destination before dialing, including redirect destinations;
  direct bypass, QUIC and WebRTC are disabled.

Two more safe-mode limits worth stating: response bodies are bounded at 32 MiB
whether or not the server declares a content length, and a `fetch` call is
capped at three times its `timeout` in total. Compat mode preserves the frozen
worker's unbounded response and retry/redirect quirks.

### Compatibility modes and certification

Request/response schemas are golden-pinned to the Python wrapper this
surface replaced. Every call is `browser::<leaf>`: the wrapper's
`scrapling::screenshot` is `browser::screenshot-url` here, while
`browser::screenshot` is the interactive session screenshot. The
`stream_name` crawl input is accepted for compatibility but ignored.

`security_mode: safe` is the default. It keeps SSRF checks and resource
ceilings, refuses network options the safe engine cannot enforce, rejects
`verify: false`, and bounds adaptive storage. `security_mode: compat` is only
eligible on Tier-1 Linux x86_64/aarch64 builds produced with the certified
curl-impersonate and Chromium artifacts. Other targets reject compat instead
of silently degrading. Eligibility is not a claim that an arbitrary local
build is certified: builds without the frozen artifacts return a capability
error, and callers should keep using safe mode.

The parser/query core, CSS-to-XPath translation, XPath 1.0 evaluation, Python
regex behavior, Markdown conversion, selector generation, and adaptive
relocation are repository-owned compatibility implementations covered by
exact differential fixtures. Adaptive queries persist element identities in
SQLite at `adaptive_storage_path`; parse functions remain auto-allowed, so
operators should treat that path as durable worker state. Safe mode enforces
`adaptive_max_bytes` (256 MiB by default) and rolls back a write that would
exceed it. Compat mode keeps the frozen worker's unbounded behavior.

Safe HTTP uses the bounded native engine. Compat HTTP is linked to the frozen
curl-impersonate archive; compat browser calls use the certified Chrome build
through raw pipe/WebSocket CDP and reproduce the frozen Playwright/Patchright
sequences. Persistent browser sessions, proxy rotation, remote CDP,
Cloudflare handling and screenshot transforms use that same private runtime.
Certified builds fail when pinned artifacts are absent or mismatched; there is
no silent fallback from compat to safe.

The standalone `scrapling` worker was the oracle and the production
fallback during rollout. It has been removed, and with it the Python
differentials that compared the two implementations call by call.

### The parse goldens

`tests/golden/schemas/browser.*.json` and `tests/golden/behavior/**` are the
frozen record of what the Python implementation answered, captured while both
ran side by side. They are no longer regenerable — the generator ran against
that implementation — so they are now ordinary regression fixtures: a test
failure means this worker's behavior moved, and the fixture is only ever
updated by hand, deliberately, with the change explained.

## Configuration

Stored in the `configuration` worker under the `browser` key. `data_dir` is
read at startup; `engine`, `executable`, `headless`, and the viewport apply
the next time the browser process launches (the first live tab after boot,
or after every tab went to sleep). Scrapling settings live in an isolated nested
block: bulk/default policy can be read per call, while the session cap, idle
timeout, and adaptive database path are snapshotted at worker startup.
Restart after changing a startup-snapshotted value.

```yaml
browser:
  engine: chromium          # chromium | lightpanda | obscura (see Engines above)
  executable: ''            # empty = auto-detect Chrome/Chromium/Edge (then the browser::chromium::install copy), or `lightpanda` / `obscura` on PATH
  chromium_version: null    # optional exact Chrome for Testing install pin
  chromium_sha256: null     # 64 lowercase hex SHA-256 of this platform's ZIP; required with a version pin
  data_dir: ./data/browser  # profile/ (cookies, logins), downloads/, tabs.json; startup setting
  headless: true            # false shows a real window locally
  allow_unsandboxed_chromium: false # opt in only in an isolated environment
  max_sessions: 4           # tabs with a page open at once; the LRU unwatched tab sleeps past it
  console_buffer: 500       # per-session console ring buffer (entries)
  network_buffer: 500       # per-session network ring buffer (entries)
  viewport_width: 1280
  viewport_height: 800
  default_timeout_ms: 30000 # navigation/act/evaluate default
  max_timeout_ms: 120000    # ceiling; caller timeout_ms clamped DOWN to this
  inactive_after_ms: 1800000 # unused, unwatched tabs sleep after this (incognito closes); 0 disables
  screenshot_quality: 60    # JPEG quality 1-100 (screenshots)
  frame_density: 2          # 1-3: device pixels per CSS pixel the live view can stream; see below
  live_view_quality: 70     # JPEG quality 1-100 of live-view frames
  allowed_schemes: [http, https] # add `file` explicitly to permit local files
  max_snapshot_nodes: 2000  # a11y outline size cap
  default_origin_policy:    # omitted fields default to allow
    access: allow
    downloads: allow
    uploads: allow
    scripting: allow
  origin_policies:
    'https://app.example.com:8443':
      uploads: deny
    app.example.com:
      scripting: deny
  allow_history_access: true
  allow_cookie_import: true
  require_network_isolation: false # only worker-launched, network-isolated Chromium when true
  allow_attach: false       # external CDP also requires block_host_networks: false and route_resolver: null
  block_host_networks: true # protected ranges and directly connected prefixes
  block_networks: []        # extra IPv4/IPv6 CIDRs to refuse, even when block_host_networks is false
  allow_host_networks: []   # exact host:port exceptions, e.g. ['192.0.2.10:8080'] (placeholder) for a LAN page
  allowed_proxies: []       # upstream proxies an incognito tab or route resolver may use; empty = none
  proxy_callers: []         # exact caller.worker_name values allowed to request a per-tab proxy
  route_resolver: null      # optional function id returning engine, route, or refused for each host

  scrapling:
    security_mode: safe        # safe | compat; compat is Tier-1 certified builds only
    chromium_executable: ''    # certified Chrome path; empty = discovery
    allow_loopback: false      # true = permit 127.0.0.1 / ::1 in outbound calls

    defaults:
      impersonate: chrome
      headless: true
      network_idle: false
      proxy: ''
      include_html: false

    max_bulk_concurrency: 5
    max_sessions: 8
    session_idle_timeout_s: 900
    adaptive_storage_path: data/scrapling/elements.db # relative to III_COMPOSE_DIR
    adaptive_max_bytes: 268435456 # safe only; compat preserves the unbounded wrapper behavior
```

`frame_density` (default 2) launches Chromium with
`--force-device-scale-factor`, so a native viewer on a dense screen can ask
for frames at up to that many pixels per CSS pixel (see
[Live view for native viewers](#live-view-for-native-viewers)). At 1 a
phone's view gets about 41% of the pixels it shows, and text is blurry; at
2, about 82%. Measured against 1, the tap-to-frame time (about 90 ms) and
the frame rate (28-30) do not change; a viewer streaming at scale 2
receives about 2.5x the bytes per frame, and only while the page changes (a
412x915 text page at quality 60: about 45 KB per frame at 1x, 113 KB at 2x,
plus a third more as base64 on the bus). The setting is the whole
browser's, so every tab, watched or not and agent-only ones included,
rasterizes at that density: about 10-15% more Chromium memory (some 48 MB
for the first tab, 16-19 MB for each further one, 30-40 MB more for a
watched one). On a small host running many agent tabs, set it to 1.
Screenshots, PDFs, picks and `browser::act` coordinates stay in CSS pixels
whatever the setting, since every tab keeps an explicit device scale factor
of 1, and the console keeps getting CSS-sized frames.

`allowed_schemes` defaults to `http` and `https`. Existing configuration is
preserved when upgrading: remove `file` from an existing `allowed_schemes` list
to adopt the safer default. Add `file` explicitly when a local document must
be opened and rendered, which is how `document::ocr` gets pixels out of a
scanned PDF. Navigation is not checked against a session's filesystem scope
the way the workers that read files directly are, so anything that can reach
`browser::navigate` can open any file this process can read.

Origin policy keys do not accept wildcards. An exact origin, including its
scheme and non-default port, wins over a bare host; a bare host matches any
scheme or port. Origin keys are URL-normalized before matching, including
lowercased hosts and removal of explicit default ports; bare-host keys match
case-insensitively. URLs with no matching key use `default_origin_policy`.
Each policy field defaults to `allow` when omitted.

Sessions started while any origin policy is configured reload the policy on
every top-document request, so edits apply to their later navigations. A
session started with no origin policy does not enable interception; adding the
first policy later applies the navigation gate to new sessions.

The compatibility fields are part of the stable configuration surface.
Non-Tier-1 or artifact-free builds retain safe mode and reject compat
explicitly instead of approximating it.

The declared production envelope is 4 GiB memory and 2 CPUs. Tier-1 release
validation budgets for five concurrent browser processes; that is a release
test envelope, not permission to exceed configured session caps.

## Event functions

The worker hosts one function per kind of browser event. Each is private
(only this worker calls it), and its handler returns the event it is called
with, so an observer receives the event. The worker calls a function only
while something observes it. Other workers and the console UI observe them
with `iii.observe`:

| Function | Args | Called when | Event (what observers receive) |
|---|---|---|---|
| `browser::on-session-started` | none; filter on `input.session_id` | A tab opened and is ready | `{ session_id, url, headless, preview, timestamp }` — `preview: false` when the opener passed `preview: false` to `sessions::start` (the console's own tab controls do) |
| `browser::on-session-stopped` | none; filter on `input.session_id` | A tab closed for good | `{ session_id, reason: "stopped" \| "idle" \| "expired" \| "crashed", timestamp }` |
| `browser::on-session-updated` | none; filter on `input.session_id` | A tab woke (`active: true`), went to sleep (`active: false`), or its live page's title changed (`active: true`) | `{ session_id, active, url, title, timestamp }` |
| `browser::on-navigated` | none; filter on `input.session_id` | The page committed a navigation | `{ session_id, url, timestamp }` |
| `browser::on-console-event` | none; filter on `input.session_id` | A console/log/exception entry was captured | `{ session_id, entry }` |
| `browser::on-network-event` | none; filter on `input.session_id` | A network request completed or failed | `{ session_id, entry }` |
| `browser::on-picked` | none; filter on `input.session_id` | The human picked an element in inspect mode | `{ session_id, element, timestamp }` |
| `browser::on-handoff-requested` | none; filter on `input.session_id` | A session paused for a human step (CAPTCHA, 2FA, payment) | `{ session_id, handoff_id, instructions, timestamp }` |
| `browser::on-handoff-resolved` | none; filter on `input.session_id` | A paused handoff finished | `{ session_id, handoff_id, via: "in_page" \| "confirm_call" \| "timeout" \| "cancelled", timestamp }` |
| `browser::on-download-changed` | none; filter on `input.session_id` | A download started, progressed, or finished (re-read `browser::downloads::list`) | `{ session_id, timestamp }` |
| `browser::on-frame-event` | `{ session_id? }` | Internal: a live screencast frame of a watched tab (console viewport plumbing) | `{ session_id, frame, width, height, frame_seq, timestamp }` |
| `browser::on-chromium-install-progress` | none; filter on `input.job_id` or `input.phase` | A `browser::chromium::install` job entered a phase or moved ~1 % (at most every 250 ms) | `{ job_id, phase: "resolving" \| "downloading" \| "extracting" \| "verifying" \| "done" \| "failed", version?, bytes_done, bytes_total?, path?, error?, hint?, timestamp }` |
| `browser::on-crawl-item` | `{ crawl_id? }` (at most 256 bytes) | A `browser::crawl` page was crawled, or the crawl ended | `{ crawl_id, event: "item", seq, item, truncated }` per page in `seq` order, then `{ crawl_id, event: "done", seq, stats, retained, dropped_events }`; see Fetching, sessions and crawl |

Delivery. iii delivers each call to every observer whose filters match, with
two exceptions:

- `browser::on-frame-event` gives each frame to the observers of its tab
  (args `{ session_id }`) and to the observers without args, and the frame
  pump copies no frame for a tab nobody observes. Viewers observe with
  `max_in_flight: 1`: one still painting a frame skips the frames that
  arrive meanwhile.
- `browser::on-crawl-item` calls each matching observer's target itself, with
  the event as its payload, and waits for the answer (5 s each). The caller
  gets `null` once every target answered or timed out. The crawl awaits each
  call, so a consumer's events arrive in `seq` order and a slow consumer
  slows the crawl. `capture` does not apply. The worker accepts at most 64
  observers (`OBSERVER_LIMIT`), and a disposed observer frees its place; an
  empty or longer than 256 bytes `crawl_id` is `INVALID_ARGS`.

Every other function takes no args: an observer that passes args gets
`INVALID_ARGS` from the engine.

```ts
// each target receives the Observed envelope; the event is its `output`

// one tab's console entries, as they are captured
iii.observe(
  {
    function_id: 'browser::on-console-event',
    filters: { 'input.session_id': { $eq: sessionId } },
    capture: ['output'],
  },
  'my-worker::on-console-entry',
)

// every tab opening and closing
iii.observe({ function_id: 'browser::on-session-started', capture: ['output'] }, 'my-worker::on-tab')
iii.observe({ function_id: 'browser::on-session-stopped', capture: ['output'] }, 'my-worker::on-tab')

// one tab's live frames
iii.observe(
  { function_id: 'browser::on-frame-event', args: { session_id: sessionId }, capture: ['output'] },
  'my-viewer::paint',
  { max_in_flight: 1 },
)

// one crawl's items: observe, wait until the observer is active, then crawl
const items = iii.observe(
  { function_id: 'browser::on-crawl-item', args: { crawl_id: 'docs' } },
  'my-worker::on-crawl-item',
)
await items.ready()
await iii.call({ function_id: 'browser::crawl', payload: { url: 'https://example.com/', crawl_id: 'docs' } })
await items.dispose()
```

`browser::on-console-event` is high-volume; observe it with an
`input.session_id` filter and treat `browser::console::read` as the durable
record. `browser::on-picked` elements carry a `ref` that `browser::act`
accepts directly, so a human pick flows straight into agent action.

### What the worker observes

- `configuration::on-updated`, filtered to the `configuration:updated`
  events of its own entry (`input.id`, `input.event_type`), with
  `browser::on-config-change` as the target, which re-reads the entry and
  applies it.
- `harness::hook::on-pre-generate`, with args
  `{ on_error: "fail_open", inject_prompt }` and `browser::inject-guidance`
  as the target, while `scrapling.inject_guidance` is on: the harness appends
  the scraping guidance to agent system prompts. Turning the setting off
  disposes the observer; turning it on observes again, without a restart.
  The observer stays `pending` while no harness runs.

## Live view for native viewers

The console's live view is anonymous: each `browser::screencast::start`
counts one more viewer and each `browser::screencast::stop` one fewer. A
native app cannot promise that stop (the OS may kill it in the background),
so it names itself instead and holds a lease:

```json
{ "session_id": "b1", "viewer_id": "android-7f3c-12-1", "lease_ms": 20000, "scale": 2.63 }
```

- `viewer_id` (up to 128 characters) makes `screencast::start` idempotent:
  the first call joins (one screencast consumer, one pane viewer unless
  `preview`), every later one only renews the lease and updates `scale`.
  Renew well inside `lease_ms` (default 20000, held to 5000..120000; the
  app renews every 6 s). `screencast::stop` with the same `viewer_id`
  releases it; an unknown or lapsed id releases nothing.
- A viewer whose lease lapsed is dropped within about two seconds (a reaper
  runs every 2 s; the worker logs `screencast viewer lease expired`). The
  screencast stops if nobody else watches, and the tab, unwatched again,
  sleeps on its `inactive_after_ms` like any other. Leases live with the
  page: a tab that sleeps or closes drops them, and the next renewal after
  a wake joins afresh.
- `scale` (0.5..3, default 1) is the frame pixels the viewer wants per CSS
  pixel. The cast runs at the largest named viewer's scale, held to
  `frame_density` (so at a `frame_density` of 1 only a scale below 1
  changes anything: smaller frames, less to send) and to at least 1 while
  the console also watches. A change restarts the cast. Frames keep reporting
  `width`/`height` as the viewport in CSS pixels, the coordinate space of
  `browser::act`, whatever the JPEG's own size.
- Every restart of the cast (a viewer joining, a resize, a navigation, a
  change of scale) brings a frame of the current viewport with a newer
  `frame_seq`, even on a page that never repaints: Chromium does not always
  send one there (the frame of a restart can come at the old size, which
  is never published, or not at all), so when none has gone out 150 ms
  after the restart the worker captures the visible viewport, sized like
  the cast's frames, and publishes it.

`browser::resize` with `mobile: true` makes the tab a phone the page can
see: the mobile viewport, touch input (`navigator.maxTouchPoints` 5,
`(pointer: coarse)`), and an Android Chrome user agent of the running
Chromium's major version with matching client hints
(`navigator.userAgentData.mobile`, platform `Android`). A left click from
`browser::act` then arrives as a tap (`Input.dispatchTouchEvent`: touch
events, then the click the page makes of them). `mobile: false` (or
omitting it) restores the desktop page exactly as the tab opened it. The
response carries `mobile` (the mode in force) and `mode_changed`: the user
agent reaches the page on its next load, so reload once when it is true. A
pane fit that is only grown because several viewers watch keeps the mode.
The emulation lives with the page: a tab that slept wakes as a desktop at
the configured viewport, so a viewer resizes again when it reattaches.

`browser::act` `scroll` takes `delta_x` (positive scrolls right) next to
`delta_y`; a scroll that names only `delta_x` moves sideways only, and one
that names neither still pages down 600 px; each delta is held to
±100 000 px, and `click_count` to 1–3. Nothing is drawn into the page
for an action, an agent's or a person's: the live view is the page as it
draws itself (`ghost_cursor` is accepted for older callers and ignored).

Every tab opens on `about:blank` before its first page; `browser::history`
never steps back (or forward) onto it, so Back from a tab's first page
answers `moved: false` at once.

## Element picking

`browser::pick::start` puts the page in DevTools inspect mode (native hover
highlight); the human's click resolves to tag, attributes, outer HTML, text,
bounds, and recent console errors, emitted as a call of `browser::on-picked`. The pick,
hint, screencast, and frame functions are internal: console-UI plumbing, not
agent surface, and they stay out of agent tool lists.
