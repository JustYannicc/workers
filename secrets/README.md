# secrets

`secrets` keeps credentials such as provider API keys out of the files you
commit. Configuration stores a reference, which is safe to version, and the
value lives in one of two stores:

- **vault** — `secret://ANTHROPIC_API_KEY`: encrypted in a local vault. A
  pasted key goes here by default.
- **env** — `env://ANTHROPIC_API_KEY`: an environment variable, read from the
  project's env file — `.env` unless `env_file` names another, which this
  worker can also write — or, when it is not there, from this worker's own
  environment. For people who prefer keeping
  keys in `.env`, and for deploys that inject them as variables.

Either way the value is handed only to the workers you allow, such as
[`llm-router`](https://github.com/iii-hq/workers/tree/main/llm-router).
Listing, inspecting and detecting secrets returns masked hints and
fingerprints, never a value.

## Install

```bash
iii call compose::add worker=secrets
```

Compose starts the worker with its `configuration` dependency. `llm-router`
depends on `secrets`, so adding the router from the registry adds it too.
Wait for `secrets::status` to register before calling it.

## Quickstart

Find a key you already have. `secrets::detect` looks in the worker's own
environment, the project's `.env` and your login shell, and reports where it
found each name:

```bash
iii call secrets::detect --json '{"names":["ANTHROPIC_API_KEY"]}'
```

```json
{"results": [{"name": "ANTHROPIC_API_KEY", "stored": false, "sources": [
  {"kind": "dotenv", "location": "/home/me/project/.env",
   "hint": "sk-ant…9f2c", "matches_stored": false}
]}]}
```

Import it and allow the router to read it. The worker re-reads the value from
the source itself; it never passes through the caller or your shell history:

```bash
iii call secrets::import --json '{
  "name": "ANTHROPIC_API_KEY", "source": "dotenv", "consumers": ["llm-router"]
}'
```

```json
{"name": "ANTHROPIC_API_KEY", "ref": "secret://ANTHROPIC_API_KEY",
 "consumers": ["llm-router"], "hint": "sk-ant…9f2c",
 "fingerprint": "3f9a0c1d2e4b5a67",
 "created_at": "2026-10-02T18:04:11.532Z", "updated_at": "2026-10-02T18:04:11.532Z"}
```

Then put the reference, not the key, in the provider's configuration
(**Settings → Workers → llm-router**, stored in `./config`):

```yaml
providers:
  anthropic:
    api_key: secret://ANTHROPIC_API_KEY
```

To keep the key in `.env` instead, pass `"store": "env"`. With a value,
`secrets::set` writes `ANTHROPIC_API_KEY=…` to the project's `.env`, replacing
an existing definition in place (or an empty `# ANTHROPIC_API_KEY=`
placeholder) and leaving every other line as it was. A variable already in
`.env` is shared as it is with `secrets::access`:

```bash
iii call secrets::access --json '{
  "name": "ANTHROPIC_API_KEY", "consumers": ["llm-router"], "store": "env"
}'
```

```json
{"name": "ANTHROPIC_API_KEY", "ref": "env://ANTHROPIC_API_KEY", "store": "env",
 "consumers": ["llm-router"], "hint": "sk-ant…9f2c",
 "location": "/home/me/project/.env",
 "created_at": "2026-10-06T12:04:11.532Z", "updated_at": "2026-10-06T12:04:11.532Z"}
```

and the provider's configuration gets `api_key: env://ANTHROPIC_API_KEY`.

The Console's onboarding wizard and every key field are built on the same
calls: pasting a key calls `secrets::set`, picking a detected one calls
`secrets::import`, and keeping a variable as it is calls `secrets::access`
with `store: "env"`. Fingerprints and timestamps above are illustrative.

## References

A reference is `secret://NAME` (the vault) or `env://NAME` (the env store),
where `NAME` matches `^[A-Za-z_][A-Za-z0-9_.-]{0,127}$`; the scheme is
case-insensitive. Provider keys reuse their environment variable name:
`secret://OPENAI_API_KEY`, `env://TYPESAFE_API_KEY`. `secrets::resolve` also
accepts the bare `NAME`, as a vault secret. The two stores are separate: the
same `NAME` can be in the vault and in `.env`, and each reference reads its
own. `III_SECRETS_KEY` is reserved and cannot be stored.

## Where values and the key live

| What | Where | Why it is not committed |
|---|---|---|
| Encrypted values | `<data_dir>/vault.json`, default `data/secrets/vault.json` in the project | `data/` is gitignored by the project template; even if copied, every value is XChaCha20-Poly1305 ciphertext |
| Master key | `III_SECRETS_KEY` (base64, 32 bytes) when set; otherwise `${XDG_CONFIG_HOME:-~/.config}/iii/secrets/<vault_id>.key` | It never lives in the project. A `key_file` inside the project directory is refused |
| Values another worker keeps | That worker's own store, when `backend` names one ([Worker backends](#worker-backends)); the vault keeps the record, not the value | The record holds the worker's name and its id for the value, nothing more |
| Env store values | The configured `env_file` (default `<III_COMPOSE_DIR>/.env`), else this worker's environment | `.env` is gitignored by the project template. It is plain text: the vault records only who may read each variable |
| References and settings | `./config/<entry>.yaml` | Paths and `secret://` / `env://` references only |

The vault and the key file are written atomically, owner-only (files `0600`,
directories `0700`). The key file is created the first time a value is stored.
Each value is sealed with a fresh nonce and bound to its name, so a ciphertext
moved to another record fails to open. The vault header records a check of the
key that sealed it: a different key is refused with `KEY_MISMATCH`, and a
missing key file is reported, never silently replaced.

Back up the key file, or use `III_SECRETS_KEY` from your CI or container
secret store. Without the key, stored values cannot be recovered and must be
entered again.

`secrets::status` answers whatever state the key is in, and its `key` says
whether the vault can be used now. When it cannot, `reason` names the cause
and a `KEY_UNAVAILABLE` error ends its message with the same value, as
`(reason: inside_project)`:

| `reason` | Cause | `fix` |
|---|---|---|
| `inside_project` | The key file would sit inside the project directory | when `key_file` points inside it and the vault's default key file is outside: create that file owner-only, then point `key_file` at it (below) |
| `no_location` | No `HOME`, no `XDG_CONFIG_HOME` and no `key_file` | none: set one of them for the engine, or `III_SECRETS_KEY` |
| `missing` | The vault was sealed with a key file that is gone | none: restore the file, or set the key it was sealed with |
| `malformed` | `III_SECRETS_KEY` or the key file is not a base64 32-byte key | none |
| `no_master_key` | Nothing is stored yet; the first value creates the key file. Not a fault | none |

```json
"key": {"ok": false, "reason": "inside_project",
        "key_file": "/home/me/project/.iii/secrets.key",
        "env_var": "III_SECRETS_KEY",
        "fix": "(umask 077 && mkdir -p '/home/me/.config/iii/secrets' && set -C && openssl rand -base64 32 > '/home/me/.config/iii/secrets/8fda.key' && chmod 600 '/home/me/.config/iii/secrets/8fda.key') # then set the secrets worker's key_file to '/home/me/.config/iii/secrets/8fda.key' and restart the engine"}
```

`fix` is one shell line for the engine's host, present only when it repairs
the cause safely: the vault has never sealed a value (a new key cannot open
values sealed under another), and the vault's default key file, named
literally, lies outside the project. The line creates it in a subshell,
owner-only, and never replaces a file that exists; the key stays in that
file, not only in an environment variable. A home inside the project puts
the default file there too, so there is no `fix`: set `key_file` to a path
outside the project, or `III_SECRETS_KEY` from a secret store. `status`
reads the key without changing anything, permissions included. A key that
does not match the vault, or a key file that cannot be read, gives
`ok: false` with no `reason`.

The env store reads `.env` each time a variable is resolved, so an edit made
by hand applies at once. It never polls the file: the operating system
reports changes to the project directory (inotify, FSEvents or
ReadDirectoryChangesW), and an event naming `.env` re-reads the shared
variables and reports what changed on `secrets::on-changed`. Where the platform
cannot watch, an edit made by hand still applies on the next resolution but
is not announced. A value it writes must fit on one line; `.env` is written
atomically and left owner-only (`0600`). Before replacing an environment
value the worker stages and syncs the replacement files and their repairs.
A preparation failure leaves both files unchanged. If the readers change, it closes the
previous grant first. Then it replaces the value and publishes the new grant. If a rename fails
it restores the old value before reopening its grant. A crash can leave
the variable unshared and owner-only temporary files beside the originals.
Check the value and readers before retrying. If a directory sync fails
after the new grant is published the replacement may already be visible.
Repair failures or an uncertain index sync block writes until reload.
Keep external editors stopped during the update.

## Functions

| Function | Purpose | Agents |
|---|---|---|
| `secrets::set` | Create or rotate `{name, value, consumers?, description?, store?}`; omitted `consumers` keep the current list. `store: "env"` writes the value to `.env`. Managers only (Access scope) | denied |
| `secrets::compare-and-set` | Worker-only vault update `{name, expected, value, consumers?}`. `expected: null` creates only if absent; otherwise matches the exact current value. The caller must be an authorized consumer; creation requires the caller as the only consumer (a manager may name others), and records it as `created_by`. Existing consumers are preserved. Returns only `{swapped}`; successful writes call `secrets::on-changed` | denied |
| `secrets::import` | Managers only. Store a value from `process_env`, `dotenv` or `login_shell`, re-read by the worker. With `store: "env"`, a value already in `.env` or the worker's environment is shared as it is, and one from the login shell is copied into `.env` | denied |
| `secrets::access` | Managers only. Replace a secret's `consumers`; `[]` revokes everyone. With `store: "env"`, shares the variable, whether or not it is set yet | denied |
| `secrets::delete` | Managers, or the only consumer of a vault secret. Delete a secret and revoke all access. With `store: "env"`, stops sharing the variable; it stays in `.env` | denied |
| `secrets::resolve` | Return `{name, value}` for `secret://NAME` or `env://NAME` to a listed consumer | denied |
| `secrets::backend-references` | Store id, pending write ids and current item references for the configured backend alone | denied |
| `secrets::get` / `secrets::list` | Metadata: `ref`, `store`, masked `hint`, `fingerprint` (vault), `location` (env), `consumers`, timestamps, last resolver, and `created_by` for a secret a worker created. `get` takes `store` too | allowed |
| `secrets::status` | Vault path, key source (`env` or `file`) and key path, count, vault format version, the `.env` the env store uses and how many variables it shares, and the master key's health as `key {ok, reason, key_file, env_var, fix}` (below) | allowed |
| `secrets::detect` | Where existing values of the given names are, with masked hints and whether each equals the stored value | approval |
| `secrets::on-changed` | Private: the worker calls it with every change event (below); other workers observe it | denied |

`secrets::resolve` errors with `INVALID_REFERENCE`, `SECRET_NOT_FOUND` or
`SECRET_FORBIDDEN`. For `env://NAME`, a variable shared with nobody (or not
with the caller) is `SECRET_FORBIDDEN`, and one that is shared but not set is
`SECRET_NOT_FOUND`. Other codes are `INVALID_REQUEST`, `SOURCE_NOT_FOUND`
(import), `KEY_UNAVAILABLE`, `KEY_MISMATCH`, `VAULT_ERROR`, `DECRYPT_FAILED`,
`CALLER_LOOKUP_FAILED`, and with a worker backend `SECRET_BACKEND_UNAVAILABLE`,
`BACKEND_AUTH_FAILED` and `BACKEND_ERROR`. No error message contains a value. Schemas are
available through `iii call <function> --help`.

Every function above except `secrets::on-changed` is registered with
`observable: false`: observing one fails with `NOT_OBSERVABLE`. An observer
would get a copy of each input and output, a value or a key pasted into any
other field.

The "Agents" column is the default in
[`iii-permissions.yaml`](https://github.com/iii-hq/workers/blob/main/secrets/iii-permissions.yaml).
The Console calls these functions on the person's behalf.

## Access scope

`consumers` lists the worker names allowed to resolve a secret. An empty list
admits nobody, which is the default for a new secret. The same holds for the
env store: an `env://NAME` reference resolves only for the workers its grant
lists, never for every worker that asks. The caller is the
connection the engine stamps on the invocation (`_caller_worker_id`, which the
engine overwrites on every call), mapped to its worker name through
`engine::workers::list`. A worker registered in another namespace never
matches, even with the same name. Each successful resolution records
`last_resolved_at` and `last_resolved_by`.

Changing a secret is checked the same way. A **manager** may create a secret
with `secrets::set`, set its value, share it with `secrets::access`, import
one and delete one. Managers are the worker names in the configuration's
`managers`, `["ade"]` by default: the Console, acting for the person. `iii
call` from a terminal connects under a name of its own (`<host>:<pid>` on iii
0.27), so it is not a manager: the changes in Quickstart are made in the
Console. Any other worker writes only its own secrets, with
`secrets::compare-and-set`: it creates one with itself as the only consumer
(a manager may name others), and may delete a vault secret it is the only
consumer of. Everything else is `SECRET_FORBIDDEN`, so a worker cannot add
itself to a secret's consumers and resolve it, nor create one that hands
another worker a value of its choosing. Any consumer of a shared secret can
still rotate it for all of them with `secrets::compare-and-set`, as before. A secret a worker created carries `created_by`, and a
manager may not write into it or share it with more workers (taking
consumers away stays allowed): the worker could have taken the name before the
person stored a key under it. Delete it first, or use another name. Each of these checks is made on the secret as it is under the vault
lock. Managers are matched by name like consumers: add a worker only when it
decides who gets what for the person.

Two kinds of entry cover callers that are no worker of their own. An entry
with `*` matches any run of characters: `iii-cli:*` admits `iii call` from a
terminal, which connects as `iii-cli:call` on iii 0.27.1. The entry
`(unlisted)` admits a connection the engine stamps but does not list as a
worker: the Console's page is one, since it calls through ADE's proxy with the
browser SDK, which registers no worker name, so `ade` alone does not let the
Console change a secret. Worker names are what a connection says it is, not
proof: anything that can reach the engine can connect under a manager's name,
open an unlisted connection, or call itself `iii-cli:call`. These checks keep
honest workers to their own secrets; they are no boundary against a program
that lies about its name.

## Detection sources

| `kind` | Reads |
|---|---|
| `process_env` | The `secrets` worker's own environment |
| `dotenv` | `<III_COMPOSE_DIR>/.env` (`KEY=VALUE`, comments, `export`, single or double quotes, inline ` #` comments) |
| `login_shell` | `$SHELL -ilc` printing a marker and `env -0`, with stdin closed, stderr discarded and a 4 s limit. The shell runs in its own session, with `III_RESOLVING_ENVIRONMENT=1` set so a shell profile can skip slow setup |

A source that is missing, broken or slow contributes nothing; it never fails
the call. Only the requested names are kept from a source, and only masked
hints leave the worker. Login-shell detection is Unix-only.

## Observing changes

| Function | Args | Delivery | Called when |
|---|---|---|---|
| `secrets::on-changed` | none; filter on `input.name` or `input.ref` | iii delivers each call to every observer whose filters match, fire-and-forget | A secret is created, rotated, deleted or its consumers change; for the env store, also when an edit to `.env` sets, changes or removes a shared variable |

The function is private: only this worker calls it, and any worker may observe
it. Its handler returns the event it is called with:

```json
{ "name": "ANTHROPIC_API_KEY", "ref": "secret://ANTHROPIC_API_KEY",
  "action": "created", "fingerprint": "9f2c…", "updated_at": "2026-10-29T12:00:00Z" }
```

`action` is `created`, `rotated`, `deleted` or `access_changed`. `ref` names
the store (`secret://NAME` or `env://NAME`); env store events carry no
`fingerprint`. The event never carries a value: a target that needs the new
value calls `secrets::resolve`.

Select secrets with filters: `input.name` for a name in both stores,
`input.ref` for one store. Without filters, an observer receives every change.

```rust
use iii_sdk::{Capture, Source};
use serde_json::json;

iii.observe(
    Source::function("secrets::on-changed")
        .filters(json!({ "input.ref": { "$eq": "secret://ANTHROPIC_API_KEY" } }))
        .capture([Capture::Output]),
    "my-worker::on-secret-change",
);
```

```typescript
iii.observe(
  {
    function_id: 'secrets::on-changed',
    filters: { 'input.name': { $in: ['OPENAI_API_KEY', 'ANTHROPIC_API_KEY'] } },
    capture: ['output'],
  },
  'my-worker::on-secret-change',
)
```

## Keeping values out of observers and traces

The `secrets::*` functions above refuse observers, but the function that
*calls* them does not unless you say so. A function is observable by default,
and for an observable function:

- every observer that captures `input` or `output` gets the call's payload;
- the engine stores the payload in the call's trace span, as the
  `iii.invocation.input` and `iii.invocation.output` events (attribute
  `iii.payload.json`). Traces are kept for the configured trace retention
  (`trace_storage.retention_seconds`, 30 days by default), and nothing redacts
  them.

So a `myapp::connect-stripe { api_key }` that passes the key on to
`secrets::set` leaks it, even though `secrets::set` itself does not. A
non-observable function's span carries no payload events.

Register every function whose input or output can hold a credential with
observable off:

```rust
iii.register_function(
    "myapp::connect-stripe",
    RegisterFunction::new_async(handler).observable(false),
);
```

```typescript
iii.registerFunction('myapp::connect-stripe', handler, { observable: false })
```

```python
iii.register_function("myapp::connect-stripe", handler, observable=False)
```

Better still, keep the value out of your function entirely:

- When the key is already in the environment, `.env` or the login shell, call
  `secrets::import`. This worker reads the value from the source itself, so
  only the name passes through your function.
- Pass references (`secret://NAME`, `env://NAME`) between functions, never
  values. A consumer resolves the reference with `secrets::resolve` when it
  needs the value.
- Do not echo the value in an error message or a returned object. Return the
  reference, or the masked `hint` that `secrets::set` returns.

## How llm-router uses it

`llm-router` depends on this worker. A provider slice whose `api_key` is
`secret://NAME` or `env://NAME` makes the router resolve it through
`secrets::resolve` instead of reading a literal key. Add `llm-router` to that
secret's consumers. The router caches the value, observes `secrets::on-changed` to
refetch it and refresh that provider's model list (an edit to `.env` included),
and reports `credential_source: "secret"` with `credential_ref` (and
`credential_error` when it cannot resolve) in `router::provider::list`.
Other workers can adopt the same pattern, for example `judge-typesafe` with
`secret://TYPESAFE_API_KEY` (it reads `secret://` references only for now).

## Configuration

```yaml
data_dir: data/secrets   # vault folder; relative paths resolve against the project
key_file: null           # master key file; absolute or ~/, outside the project
env_file: .env           # the env file env:// references read and the console writes
managers: [ade]          # workers that may change any secret (Access scope); `*` patterns and (unlisted)
# backend:               # where new vault secrets keep their values; absent: vault.json
#   provider: worker
#   worker: vault-keeper # serves vault-keeper::secrets::put, get, delete
#   timeout_ms: 8000     # per forwarded call, 1000 to 9000 (a compare-and-set's whole budget)
# keep_in_vault:         # name patterns (`*` a wildcard) always sealed in vault.json; default none
#   - ONEPASSWORD_*_KEY
```

Every Compose namespace has its own `secrets` entry (`<namespace>-secrets`),
so each environment or namespace can keep its keys in its own env file. Set it
in that entry's file, `./config/<namespace>-secrets.yaml` (an edit applies
without a restart), with `iii call configuration::set`, or per container in
`worker-compose.yaml` (the ADE has no settings form for this worker yet):

```yaml
containers:
  secrets:
    worker: package://secrets
    config_override:
      env_file: .env.staging
```

`env_file` is relative to the project unless it is absolute or starts with
`~/`. A missing file is not an error: references then read this worker's
environment, and the first key saved through the console creates the file
(owner-only). Pointing `env_file` at another file takes effect at once: the
worker follows the new file, and every shared variable whose value differs
there is reported on `secrets::on-changed`, so consumers stop using the old
file's values. Keep every env file out of Git (the project template ignores
`.env` and `.env.*`).

`III_SECRETS_KEY` overrides `key_file`. The worker reads it once at startup
and removes it from its own environment, so shells started by `secrets::detect`
do not inherit it.

## Worker backends

With `backend: {provider: worker, worker: <name>}`, a new vault secret's value
is kept by that worker instead of in `vault.json`: a password manager, a cloud
secret manager, anything a worker can reach. `secrets` keeps the record (name,
`consumers`, `hint`, `fingerprint`, last resolver), so `secret://NAME`, every
`secrets::*` function, the consumer check, `secrets::on-changed` and the
Console's key forms work as before. `get` and `list` show the worker as
`backend`, and never call it.

- **A secret stays where it was created.** Changing `backend` applies to secrets
  created from then on; a rotation (`set`, `compare-and-set`, `import`) writes
  to the worker that already holds the value. Two exceptions: a rotation that
  worker cannot take, and a name `keep_in_vault` names (both below).
- **A write never overwrites a live item.** Every value, a rotated one
  included, goes to a new item. The record moves to it only once the vault
  has saved it; until then the old item stays live, so a write that fails,
  or that the worker finishes after `timeout_ms`, can leave only an item no
  record points at, never change the value a secret resolves to.
- **The vault file.** A worker-held record has empty `nonce` and `ciphertext`
  and a `backend: {worker, reference}`; the master key still fingerprints every
  value. On first open with a backend configured or worker-held records,
  `secrets` upgrades version 1 or 2 to version 3. It records a random store
  id, the record count and a map of pending writes. The key file, existing
  records and backend items stay unchanged. A file-only store that has never
  used a backend stays at version 1.
  Before the first version 3 write the worker saves the exact old bytes
  beside the index as `vault.v<version>.<source-mtime-micros>.<sha256>.json`.
  It syncs the copy, checks the bytes and, on Unix, verifies mode 0600 and
  syncs the directory. It records the basename in `backend_index.pre_migration`
  and never deletes the copy. A failed backup leaves reads available and
  blocks writes and inventory until a successful reload after repair.
  The index must be a regular file. New files and backups require exclusive
  creation by hard link. Use real directories for the vault and key and
  regular files for both. Confirm that the service account can create a
  hard link and sync each directory before upgrading.
  A directory sync error after a rename on Unix
  means the replacement is visible but may be lost on restart. The worker
  returns an error, keeps both backend items and blocks writes and inventory
  until reload. Check the index before retrying.
  Older workers refuse version 3 even after the last remote record is gone.
  To roll back, stop writes and restore the kept file with its matching key
  and previous worker. Later writes disappear from the index. Their new
  items can remain unreferenced, and older references can point at removed
  items or obsolete values. Never use a stale snapshot to authorize cleanup
  or run two writers against the same index. A clone shares the original
  store id, and record counts cannot detect a consistent stale copy.
  Restore matching environment values too, since the old grants apply again.
- **Dropping items.** Removing a secret drops its record first; a rotation
  saves the record that points at the new item first. Then the old item is
  dropped, in the background after the commit, not ordered against the reply:
  the reply and `secrets::on-changed` wait for no worker. Before it is
  dropped, the vault's directory is synced, so the saved record survives a
  crash; when that sync fails, the old item is left in the backend and logged
  with a count instead. Windows cannot sync a directory, so there
  every item a rotation replaces or a delete removes is left in the backend's
  own store, and logged, for you to remove there. When the vault cannot save
  a record, the new item is dropped instead and the old one kept, and the
  caller gets the vault's error. A worker that cannot drop an item is logged
  with a count, and the secret is gone or rotated either way.
- **No worker is called while the vault lock is held.** A write (`set`,
  `import`, `compare-and-set`) reads the record under the lock, releases it,
  asks the worker, then takes the lock again to commit, so a slow worker
  delays only the calls for its own secrets. `set` and `import` apply to the
  record as it is by then: of two writes of a secret, the last to commit
  wins, and one that races a delete creates the secret again.
  `compare-and-set` commits only if the record still points at the item it
  compared and the caller is still a consumer; otherwise it answers
  `swapped: false`, so of concurrent swaps one wins. When the vault no longer
  keeps the value with the worker it asked by the time it commits (a reload
  changed the vault or `backend`, or the secret was made elsewhere
  meanwhile), a write starts over, three tries in all, a `compare-and-set`
  only within its budget; then it answers `SECRET_BACKEND_UNAVAILABLE`. An
  item written for a write that does not commit is dropped in the
  background, unless a record points at it. A value the vault keeps is
  sealed and committed under one lock, as before.

A backend serves three functions, each registered `observable: false` with
`III_DISABLE_TRACE_PAYLOADS=1` on its process, and answers only the worker
named `secrets` in its namespace (by the engine-stamped caller, as `resolve`
checks a consumer). A `reference` is never reused for another item, even after its item is
dropped: `secrets` reads without its lock, and a reused id could answer with
another secret's value. A `put` that answers with a reference the vault
already uses is refused (`BACKEND_ERROR`, `INVALID_REPLY_REFERENCE`) and
nothing is saved. `timeout_ms` (1000 to 9000, default 8000) bounds each call
forwarded to the backend; the vault lock is only ever held for local work.
For `compare-and-set` it is the whole budget: its waits for the lock, the
read it compares against and the write share one `timeout_ms`, counted from
when the request comes in, so looking up the calling worker counts too, and
each is given only what is left. Until the record is read, the wait for the
lock is bounded by the configured worker's `timeout_ms`, or with none
configured by the default, 8000, while the vault holds a value a worker
keeps (or has not been read yet). When the time runs out, or less is
left than the write needs, the call answers `SECRET_BACKEND_UNAVAILABLE`
without starting the write. What a write needs is a guess: as long as the
read took, or for a create, with nothing to read, half of `timeout_ms`,
1000 ms at most either way. A write that times out all the same may still
be finished by the backend, and leaves an item no record points at, which
only the backend's own store lists. Local work, such as saving the vault
after the write, is not counted, and looking up the caller gives up after
5000 ms on its own, so with the cap of 9000 a compare-and-set answers a
caller that waits 10 seconds, such as `provider-openai-codex`'s credential
store, in time unless the disk stalls.
A backend takes its own credentials at startup.

| Function | Request | Reply |
|---|---|---|
| `<worker>::secrets::put` | `{name, value, store_id, write_id}` creates a new item on every call | `{reference}`, its own id for the new item |
| `<worker>::secrets::get` | `{name, reference}` | `{value}`; refuses a `reference` whose item is not `name`'s |
| `<worker>::secrets::delete` | `{name, reference}` | `{deleted}`, a boolean; `false` for an item already gone |

**Checking for unused items.** Only the configured backend worker in the
same namespace can call `secrets::backend-references` with `{}`. Its reply
is `{store_id, pending_writes, references}`. The two lists contain only that
worker's pending write ids and its current references. No secret names,
consumers or values are included. This internal function refuses observers
and fails on a missing or unreadable index, a missing record map, a count
mismatch or disagreement with the loaded index.

A backend with a strict input schema must accept the two new fields on
`put` before upgrading. Existing backends that ignore them continue storing
values, but their items remain ineligible for automatic removal.

A backend that offers orphan removal must attach both ids to each new item
when creating it. Both ids are random UUIDs. The store id persists through
restarts. A new index on an empty volume gets a different id. Existing
items without both markers must remain manual-only. Never infer ownership
from a title or attach markers to existing items.

Before each put, the vault records a fresh write id for that backend under
the vault lock. The remote call runs outside the lock. The commit replaces
the pending id with the reference in one atomic write. A rejected write
releases its reservation when possible. An interruption can leave that
specific id pending indefinitely, including across a restart. Age never
expires a pending write. On platforms without directory sync, do not use
the inventory for automated removal.

Before removal the backend must recheck the item's markers and the current
inventory. Refuse on an error, no references in the item's vault, a
different store id, a pending write id or a live reference. This depends
on a single authoritative index per store and unique item ids. A copied
index shares the original's identity. Treat clones as read-only and keep
cleanup off while restoring a backup.

**Moving existing secrets.** A secret stays where it was created, so turning a backend on leaves the secrets already in vault.json there. `secrets::move-to-backend` (managers only) moves them, one per call: without `name`, or with `dry_run`, it lists the vault secrets still in vault.json (`in_file`, and apart from those, `kept_local`, which `keep_in_vault` keeps there); with `name` it puts that secret's value to the backend as a new item, reads it back through the backend and compares, and only then switches the record to it under the vault lock, with the same name, readers, hint and fingerprint; the sealed copy goes with that commit. One the backend already keeps, or `keep_in_vault` names, is skipped (`skipped`). If the record or the backend changed meanwhile, or the value read back differs, the new item is dropped and nothing changes, so running it again is safe. No value is returned or logged.

**Values read once stay in memory.** A value a worker keeps is cached in this process's memory by the worker and its `reference`, the first time it is read or when `secrets` writes it, so `resolve` and the comparing read of `compare-and-set` ask the worker once per item, not on every call. That matters for a backend with a request limit (a 1Password Individual or Families account allows about 1,000 requests a day, account-wide), and it keeps a value already read resolving while the backend is down. The cache cannot go stale: a backend never reuses a `reference` or writes over an item, so a rotation points the record at a new entry, and the old item's entry is forgotten when it is dropped (at most 512 entries, oldest out first). The consumer check runs on every call as before. Values live only in this process's memory, zeroized when dropped; a restart starts it empty. An edit made in the backend's own store to an item `secrets` already read is not seen until `secrets` restarts; change values through `secrets::set`.

**A rotation the backend cannot take is sealed in vault.json.** Workers rewrite their own secrets: an OAuth refresh token the provider has already rotated, a session, a site's state. Losing such a write loses the account, so when `set`, `import`, or a `compare-and-set` whose value matched, cannot write an existing worker-held secret's new value to its worker (the put fails, or too little of the budget is left to start it), the value is sealed in vault.json instead, the record drops its `backend`, and the call answers as usual. A `compare-and-set` does so only if the record is still the one it compared and the caller is still a consumer, and waits for the vault lock only within its budget; otherwise the worker's error stands. When it cannot even read the worker's value to compare (the worker down and the value not read since `secrets` started), it compares `expected` with the record's fingerprint instead, a keyed hash under the vault's master key, which only the value itself matches: a match is sealed as above, anything else is a swap lost. The old item is dropped after the commit as usual, or left and logged while the worker is down. Each successful fallback logs only a count and a fixed message after commit, and the record keeps the worker's name (`fell_back_from`) through later rotations: the secret then appears in `secrets::move-to-backend`'s `in_file` and, named apart, in `fell_back`, and stays in vault.json until it is moved; moving it puts it back with the backend and clears the mark. A new secret is not sealed: when its worker cannot take it, the call fails and nothing is written.

**`keep_in_vault`** lists name patterns (`*` matches any run of characters, as in `managers`) whose values are always sealed in vault.json, whatever `backend` says: a new secret, a rotation of one a worker kept until then (whose old item is dropped), and `move-to-backend`, which skips it and lists it in `kept_local`, not `in_file`. A `compare-and-set` of one a worker keeps still compares against the worker's value. Use it for the backend's own credentials, such as the 1Password service account token's key (`ONEPASSWORD_*_KEY`), which cannot live in the store it unlocks, and for any secret you would rather keep local. It is applied with `backend`, on a reload too; a write that was out at the worker when it changed starts over. One that is not a list of name patterns does not stop the worker: every value is then kept in vault.json, and a warning says so, until it is fixed.

Before every call, `secrets` checks who would receive it: `engine::functions::info` must name the worker `backend` names, and `engine::workers::info` must list a connected worker registered under exactly that name, in `secrets`' own namespace, with the function among its own; otherwise nothing is sent, no record is written, and the call is `SECRET_BACKEND_UNAVAILABLE`. The lookups count against the call's `timeout_ms`. This stops a connection that registered the backend's function ids without that worker's name (on iii 0.27.1 the engine otherwise names the id's first segment as its worker); it does not stop a process that registers under the backend worker's own name while the real one is down, nor a change of host in the milliseconds between the check and the call, which includes the moment the real worker disconnects: the engine still lists it then while another connection may already have taken its function ids. A backend worker named `iii-cli:…` is refused, since the engine lets any number of connections use such a name.

A failure is the reply `{"error": {"code", "message"}}`. `BACKEND_AUTH_FAILED`
passes through as itself; any other code becomes `BACKEND_ERROR`. Its
`inner_code` is the backend's code only for `SECRET_NOT_FOUND` (the record
exists, or is being made, so a missing item is the backend's to have lost),
`CALL_FAILED` and `TIMEOUT`; any other code, thrown or replied, is
`UNRECOGNIZED`. A reply without the field the table names, or a `put` that
answers with a reference the vault already uses, is `secrets`' own
`INVALID_REPLY_REFERENCE`, `INVALID_REPLY_VALUE` or `INVALID_REPLY_DELETED`,
which a backend cannot send. No other code, and no
`message`, is ever passed on, since either could quote a value. A function no
worker serves, or a call that times out, is `SECRET_BACKEND_UNAVAILABLE`,
checked on every call, so the secret is usable again as soon as the worker
registers.

## Limits

This first version is a local protected store, not a hardware-backed vault.

- With a worker backend, no `secrets::*` call holds the vault lock while a
  worker answers: writes and resolves ask it without the lock, and dropping
  an item (a delete, a replaced item) runs in the background after the
  commit. A secret kept by a worker other than the one `backend` names now is
  called with the default `timeout_ms`, 8000. `compare-and-set` compares
  against the value the backend returned when `secrets` last read or wrote
  that item, so an edit made in the backend's own store is not detected. There is no move
  of an existing secret between backends yet.
- Items no record points at can be left in a backend's own store: one a
  write created after `secrets` stopped waiting for it (`timeout_ms`), one
  whose drop failed or was cut short by a restart, and one created for a
  write the vault could not save whose drop failed too, and on Windows every
  item a rotation or delete replaced. `secrets` never reads
  them, and does not find or remove them later; clean them up in the
  backend's own store.

- The env store is as protected as `.env` is: plain text, readable by your
  user account. Its grants decide who may resolve a variable over the engine,
  not who can read the file. Use the vault for keys that should be encrypted
  at rest.

- Anyone who can read both the vault and the key file can decrypt every
  value. By default that is your own user account and root. File permissions
  are the only barrier, and they are not narrowed on Windows.
- Consumer identity is a worker name. Any process that can connect to the
  engine and register as `llm-router` in this namespace while the real router
  is not connected is treated as the router. The same holds for a manager's
  name (`ade` when the Console is not running).
- `managers` is a setting like any other: whoever can call
  `configuration::set` on the engine can add a worker to it. The caller checks
  are as strong as that function is closed to the workers you do not trust.
- `III_SECRETS_KEY` stays readable in the process table entry for the
  worker (`/proc/<pid>/environ`) by the same user, even after the worker
  removes it from its environment.
- A resolved value is plaintext in the consumer's memory and crosses the
  local engine connection. This worker turns off the SDK's payload capture in
  traces for its own handlers, and every `secrets::*` function but
  `secrets::on-changed` refuses observers (`NOT_OBSERVABLE`), which would get
  a copy of each input and output: a value, or a key pasted into another
  field. Follow changes by observing `secrets::on-changed`, whose events never
  carry a value. Each consumer is responsible for not logging
  the value it receives.
- There is no master-key rotation or OS keychain integration yet. Rotate an
  individual secret with `secrets::set`.
