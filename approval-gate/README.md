# approval-gate

The policy and decision surface for human-held function calls
([spec](https://github.com/iii-hq/workers/blob/main/tech-specs/2026-06-agentic/approval-gate.md)). Four surfaces, one
worker:

1. **The gate** — `approval::gate`, a `pre_call` hook. At startup the
   worker observes the harness's `harness::hook::on-pre-call` with it. It
   evaluates per-session mode, allow-lists, inline config `rules` and, when
   one is configured, a policy function, and answers `continue`, `deny`, or
   `hold`.
2. **The filesystem-access watch** — `approval::filesystem-access-watch`, a
   `post_call` hook: the worker observes `harness::hook::on-post-call` with it
   for `shell::*` / `coder::*`. It watches for a jail-scope
   `filesystem_access_request` on a dispatch failure and converts it into a
   `filesystem_access` hold, so the raw rejection does not reach the model.
   See [Folder-access grant watch](#folder-access-grant-watch) below.
3. **The decision plane** — `approval::resolve` plus the per-session settings
   RPCs (`set_mode`, `add_always_allow`, `approve_always`, …). Human/console
   only. A person's `allow` leaves a single-use receipt the released function
   can take with `approval::receipt::consume`
   (see [Approval receipts](#approval-receipts)).
4. **The pending inbox** — an **ephemeral** index of held calls
   (`approval::list-pending` / `approval::get-pending`) plus two event
   functions (`approval::on-pending-created` /
   `approval::on-pending-resolved`) that notification workers and UIs
   observe. `PendingApprovalRecord.kind` (`"function"` |
   `"filesystem_access"`) tells a console which prompt to render.

The worker keeps **no resolved-approval history**: a record exists only while
a call is held (a receipt, in memory, only while the released call runs); every record has an explicit deletion path (resolve, turn
abort, session delete). The transcript's `function_result` and the calls of
`approval::on-pending-resolved` are the audit trail. Holds do not expire:
they wait until a human resolves or the turn/session is purged.

## Standalone caveat

This worker codes against the harness contracts
(`harness::hook::on-pre-call`, `harness::hook::on-post-call`,
`harness::function::resolve`, `harness::on-turn-completed`,
`harness::filesystem::grant`/`grants` — see harness.md § Hooks / § API
Reference) and session-manager's `session::on-deleted`. Its observers of the
harness and session-manager functions stay `pending` while a sibling is not
running and become active when the sibling registers its function, so start
order does not matter: the worker boots and serves its RPCs either way.
Lacking `harness::filesystem::grant`/`grants` specifically degrades
`approval::filesystem-access-watch` alone (see
[Folder-access grant watch](#folder-access-grant-watch)) — it never holds,
the rest of the worker is unaffected. The `configuration` worker is the one
hard dependency — it is enabled by default in the engine, and a failed
register/fetch aborts boot. The integration suite exercises the harness
surface against in-process fakes and, when the harness binary is available,
the real harness worker.

## Install

```bash
iii call compose::add worker=approval-gate
```

## Quickstart

```bash
cargo build
./target/debug/approval-gate --url ws://127.0.0.1:49134
```

The authoritative config lives in the engine's `configuration` worker (no
committed `config.yaml`); pass `--config <file>.yaml` only to seed the entry on
its very first registration. A seed that fails to load (it cannot be read,
parsed or validated) is skipped with a warning when an entry is already
stored, as on a restart, and boot goes on with that entry. On a first boot,
with nothing stored, boot fails instead: registering would seed the
built-in defaults, not what the file was for (under `--pinned` the gate
starts on its pin instead, registering nothing; see "Signed decisions"). On a restart the stored entry
wins over a seed that loads, too; when the seed's `never`, `always_ask`, `ask_each_time` or
`policy` differ from it, the gate logs that they were not applied. Change a
running gate's floor with `configuration::set`, not with its seed; under
`--pinned` (see "Signed decisions") a stored entry only adds to the pinned
floor, and the keys and the policy change only with a new file and a
restart.

Hold → decide → release. With the default `deciders`, decisions come from
`iii call` in a terminal that reaches the engine (see [Who decides](#who-decides)):

```bash
# A held call shows up in the inbox…
iii call approval::list-pending
# …the whole arguments, when the excerpt says `arguments_complete: false`…
iii call approval::get-pending session_id=s_1 function_call_id=c_1 full_arguments=true
# …a human allows it (the harness runs the released call)…
iii call approval::resolve session_id=s_1 function_call_id=c_1 decision=allow
# …or denies it with a reason the model can adapt to.
iii call approval::resolve session_id=s_1 function_call_id=c_1 decision=deny reason="not on prod"
```

## Permission model

Per-session mode plus two allow-lists, under a deployment floor no mode
lifts, evaluated in this order (steps 4-7 ported unchanged from the proven
implementation):

1. `approval::*` target → **deny** (`human_only_function`, even under
   `full` — self-escalation defense). `configuration::*` is not human-only:
   see step 2 and [Agent exposure](#agent-exposure)
2. **`never`** match → **deny**, in every mode; no grant lifts it. While
   any floor list has entries, a configuration write → **deny**
   too, in every mode (`floor_protects_itself`, below)
3. **`ask_each_time`** match → **hold**, in every mode; no standing grant
   lifts it. A matching inline deny or, when no inline rule matches, a policy
   denial or unavailable policy still denies the call. A person can approve
   a held call once through `approval::resolve`
4. **`always_ask`** match → **hold**, in every mode, unless the first
   inline rule to match the call is a `deny`, or no inline rule matches and
   the `policy` denies it or cannot answer (it stays denied, over any grant:
   the floor only ever makes the gate stricter), or an `approved_always`
   grant covers that exact function (see below for who can make one) and
   the `rules` list is valid as a whole;
   `always_allow`, `allow` rules and a policy `allow` do not lift it
5. mode `full` → allow
6. `approved_always` hit → allow (**every** mode — remembered human decisions)
7. mode `auto` **and** `always_allow` hit → allow (dormant under `manual`)
8. fall through to configuration **`rules`** (first match wins):
   `allow` → allow · `deny` → deny
9. no rule matched: ask the configured **`policy`** function —
   `allow` → allow · `deny` → deny · `needs_approval` → **hold**; a
   reply without a valid `decision` → **hold**; a failed or timed-out call →
   **deny** (`gate_unavailable`). With no `policy` configured → **hold**.
   Under `--pinned` the policy is the pinned file's, whatever the stored
   entry says.

Step 8 restores the spec's policy step
([§ Yaml policy dependency](https://github.com/iii-hq/workers/blob/main/tech-specs/2026-06-agentic/approval-gate.md#yaml-policy-dependency)).
Inline `rules` are the operator's explicit lines and always win; the policy
decides the rest, so it can judge what a glob cannot (a call's arguments,
which functions write). `approval::*` targets never reach it.
The gate calls the policy function in its own namespace with

```jsonc
{ "function_id": "mail::send", "namespace": "laptop", "session_id": "s_1", "args": { /* whole, credentials replaced */ } }
```

`namespace` is omitted when the harness sends none. `args` are the call's
arguments with the values under credential-named keys replaced by
`"<redacted>"`: a key is trimmed, lowercased and stripped of `-` and `_`,
then matched on its ending (`password`, `passcode`, `secret`, `secrets`,
`token`, `jwt`, `bearer`, `apikey`, `privatekey`, `sshkey`, `auth`,
`authorization`, `authheader`, `credentials`, `cookie`, …), so
`accessToken`, `x-api-key` and `Set-Cookie` are caught while `max_tokens`
is not. A page token (`pageToken`, `next_page_token`) is a cursor and stays,
and so does a `true`, `false` or `null` under a credential-named key
(`skip_auth: true`). The called function's own contract counts too: before
it asks, the gate reads the function's registered request schema
(`engine::functions::info`, within the policy's budget: at most 500 ms, and
at most half of `timeout_ms`), and a value under a property marked
`"writeOnly": true` is replaced as well, however its key is named
(`secrets::set` marks its `value` so). The schema is read in the namespace
the call runs in, and followed through `$ref`, `allOf` / `anyOf` / `oneOf`,
nested properties and array items. When it cannot be read in time, holds a
reference the gate cannot resolve, marks values under keywords the gate does
not follow (`patternProperties`, `if` / `then` / `else`, …), is too large to
walk, or is walked into deeper than 64 levels by the arguments, every
argument value is replaced and only the keys reach the policy, with
`args_withheld: true` on the request; an `allow` from a policy that saw no
values then holds the call instead. A
function that registers no schema is judged by key names alone. When only
some values are withheld, the policy's answer stands: it decides without
them, so a policy that must judge a value should not let it sit under a
credential-named key or a marked property. A function whose worker predates
its marks (a `secrets` older than the one that marks `value`) is judged by
key names only. A
credential inside a value is not caught: a header
in a shell command or a token in a URL reaches the policy as written. Nothing else is clipped or
cut: a policy that judges arguments must see all of them, or a call padded
past a clip would slip by it. It expects

```jsonc
{ "decision": "allow" | "deny" | "needs_approval", "reason": "…", "rule_id": "…", "matched_constraint": { … } }
```

Only `decision` decides, and only as one of those three strings: a reply
without one (a map such as `{"allow": null}` included) holds the call, and an
optional field of the wrong type is dropped, so it never turns a `deny`
into a hold. A `deny` uses the permissions envelope: `rule_id` names the
rule (the policy function's id when the reply has none usable) and `reason`
goes into the message the model sees, both put on one line and clipped to
256 characters; a `matched_constraint`'s field, operator and value reach it
too, each string in them made one line the same way, and a value longer
than that as one clipped line. When the constraint's field names a
credential (`password`, `args.apiKey`) or an argument the contract marks,
its value is replaced by `"<redacted>"`. A failed or timed-out call tells the model only that the
policy did not answer; the error goes to the gate's log. Unknown reply
fields are ignored. The gate waits `timeout_ms` and no longer; the policy call
gets the same deadline and runs as a task of its own, so it still ends there
and drops its waiting reply after the gate has stopped waiting. `approval::evaluate` asks the
policy the same way, so keep a policy free of side effects; for a probe, a
policy `allow` counts as `needs_approval`, since a probe's arguments (a
placeholder, an observer's binding) are not those of the call that will run,
and a policy may judge arguments. With a policy configured, a redelivered
step for a call that is already held finds its pending record and holds
again without asking the policy a second time; two copies of the same step
running at once may both ask it. A stored value that does not parse as a
record counts as held too: the call holds and the policy is not asked. No
one can clear such a value through the gate: the inbox does not show it,
`approval::resolve` does not find it and the purges skip it. The harness
never expires a call a hook holds, so the call waits until its turn is
stopped (`harness::stop`), and the value stays in state until an operator
removes it: `iii call state::delete scope=approval_pending
key=<session_id>/<function_call_id>`. If the read itself fails,
the call is denied (`gate_unavailable`) rather than put to the policy again.
A held call a person allowed, reaching a later binding of the gate in the
same turn, is not put to the policy again either; `never`, the
configuration-write guard and an inline deny still deny it. A call that
`never` (or the configuration-write guard below) denies by then is denied
instead: the floor's denials run before that check, and they run again when
a person allows a held call through `approval::resolve`, which then delivers
the floor's denial instead of running it. Without a policy, a redelivered step
walks the ladder again, as it always has.

Steps 2-4 are for functions a deployment keeps away from agents in every
mode (secrets, settings, raw state) or wants a person to approve every time
(a shell, a browser). `never` wins over both approval lists when they match,
and `ask_each_time` takes precedence over `always_ask` when both match. A
call `always_ask` covers is still denied when the first inline rule to match
it is a `deny` (a `deny` an earlier `allow` shadows does not count), or, when
no inline rule matches it, when the `policy` denies it or cannot answer: a
grant does not lift those. Their
patterns use the `rules` grammar without `!` and without whitespace (globs, the `<namespace>/`
qualifier, the same compile errors), and a qualified pattern also covers a
call that names no namespace. Each list holds at most 4096 entries of at
most 512 characters each: the
gate compiles the floor once for each configuration it loads, on the first
call after a load. Under `--pinned` a list is the pinned one joined with what
the stored entry adds, so at most 8192 entries each; both full, a release
build compiles them in about 1.2 s, inside the hook's 5 s, on tokio's
blocking pool rather than the threads that serve calls. A list with an invalid pattern,
with more entries or with a longer entry, is refused as a
whole: dropping it the way a bad `rules` list is dropped would lift the
floor, so the worker does not boot with it as its stored value, a `--config`
seed with one is a seed that fails to load (above), and a hot reload keeps
the last good configuration. A reload that finds the entry `null` keeps it
too: the built-in default, with empty lists, applies only on a first boot
before anything is stored. The configuration schema
refuses the common mistakes too (`!shell::*`, `*/x`, `peer::…`, a list past
4096 entries, an entry past 512 characters), so the form rejects them before they are stored.

The floor protects itself. The human-only check covers only `approval::*`,
so without more an agent in mode `full` could call `configuration::set` on
the gate's own entry and drop its floor lists. While any of `never`,
`always_ask` or `ask_each_time` is
non-empty, the gate denies `configuration::set`, `configuration::ensure`,
`configuration::register` and `configuration::migrate` in every mode and
every namespace, whatever the grants, `rules` or `policy` (rule
`floor_protects_itself`). Reads such as `configuration::get` go through the
ladder as usual. This covers the configuration worker's write functions
only: whatever else can change the stored entry (its files under the `fs`
adapter, through a shell) can drop the floor, so keep those away from agents
or in `never`, as with `state::*` writes below. A person changes the floor
with `configuration::set`, whose
calls do not pass through the gate; the console's form for this entry has
fields for `default_mode`, `grant_reask_limit` and `rules`, not yet for
`never`, `always_ask`, `ask_each_time` or `policy`, and saving it keeps them as they are. With all floor lists empty the gate does not guard
configuration writes at all.

What lifts `always_ask` is an `approved_always` grant for that exact function
and namespace in the session, whenever it was made: a grant from before the
function was added to `always_ask` lifts it too. A `rules` list that is not
valid as a whole (below) lifts nothing: the call holds, grant or not. Grants are written by
`approval::approve-always`, which a console calls when a person picks
"approve always" on a prompt. The gate denies that function to agents
(human-only), but any caller outside the agent's turn that can reach it, and
anything that can write the `approval_settings` state scope, can make a
grant; keep `state::*` writes away from agents (or in `never`) on a
deployment that relies on `always_ask`. A pending record does not say why a
call was held, so a console cannot tell an `always_ask` hold from any other.
To make a function ask every time again in a session that has a grant for
it, clear the session's settings (`approval::clear-settings`).

| Mode | `never` | `ask_each_time` | `always_ask` | `always_ask` + `approved_always` | `rules` `allow` | `approved_always` | `always_allow` | `rules` `deny` | otherwise (`policy`, else hold) |
|---|---|---|---|---|---|---|---|---|---|
| `manual` | deny | hold | hold | allow¹ | allow | allow | dormant | deny | policy / hold |
| `auto` | deny | hold | hold | allow¹ | allow | allow | allow | deny | policy / hold |
| `full` | deny | hold | hold | allow¹ | allow | allow | allow | allow | allow |

¹ Unless the `policy` denies it, or the `rules` list is not valid as a whole
(below), which holds the call. An `approval::evaluate` probe of such a call
reports a hold while a policy applies, or while a `rules` line for the
function constrains arguments: the probe's arguments are not the call's,
which may meet a deny or the policy the probe did not.

A call both `always_ask` and a `rules` `deny` cover is denied in every mode,
and so is an `always_ask` call no `rules` entry matches that the `policy`
denies or cannot answer for, granted or not.

One call is part of the floor too: `harness::spawn` that names a `harness`
other than `iii` (a sub-agent in another harness, the harness's
chat-harnesses H32) is **held** for the person in every mode, past an allow
rule, a trust entry, an "approve always" grant and the `policy`'s allow. A
`never` match, a `rules` `deny` (the first rule to match it), or, when no
rule matches, the `policy`'s deny or its failure still deny it. Its agent
runs with the person's own permissions in that harness (their Claude Code
rules), so the person approves each one; the harness starts it only on the
release of this hold. `approval::evaluate` answers `needs_approval` for it
(or `deny`).
Without approval-gate on the engine, delegation follows the engine's trust
like every other agent call: the harness starts it with no approval, and
its permission questions still come to the person as cards.

When the configuration entry omits `rules`, the gate denies only this
worker's own `approval::*` surface; every other call **holds**. On startup the
worker seeds/backfills the stored entry so `rules` are editable in the console.

Rule patterns may name an engine namespace: prefix `<namespace>/` to match
one namespace (`laptop/shell::*`); a bare pattern matches every namespace.
The qualifier must be a plain, non-empty namespace: `*/shell::exec` or
`/shell::exec` is a compile error, as is a doubled slash (`laptop//shell::exec`), and the list is then not valid as a whole. Nor is a list with an entry
the gate cannot read (an unknown key, `action`, mode or constraint kind, a
`rule_id` that is not a string). Such a list runs only its readable `deny`
lines (each that compiles), so a typo in one line never loosens another's
deny; the list itself allows nothing (a call a deny line matches is denied,
even one an earlier `allow` shadowed; any other holds), a
grant does not lift `always_ask`, and nothing is seeded into auto mode; mode
`full`, grants and auto-mode trust already stored still apply as they do
before any list, while a session first stored during that time starts with
no auto-mode trust and keeps none after the list is fixed. The gate logs which entry broke it by its place in the
list, never its content. The
`policy` function is not asked about an unmatched call then (it would decide
calls the broken lines meant to deny); on the `always_ask` path, where it
can only deny, it still is.
For a call that names no namespace (an older harness), a qualified `deny`
still matches and a qualified `allow` does not, so it fails closed.
A pattern whose id starts with `hub::` or `peer::` uses a mesh id prefix that
no longer exists. A mesh function keeps its id and lives in the namespace of
its machine: write `<namespace>/<function id>`. `peer::laptop::shell::exec`
becomes `laptop/shell::exec`, `hub::shell::exec` becomes `hub/shell::exec`,
and `peer::*` becomes one rule per machine, such as `laptop/*`. One such rule
stops the whole list from loading, and the gate then asks for every call.
A bare `deny` written for a mesh id's old spelling (`!laptop::shell::exec`,
`!*::shell::pty::*`) still denies the call in another namespace, ahead of
every allow, for now: a call to `shell::exec` in namespace `laptop` is also
checked as `laptop::shell::exec`. An `allow` in that spelling matches nothing,
so the call asks. Write `<namespace>/<pattern>` instead; a later release drops
the old spelling.
"Approve always" grants take no `<namespace>/` qualifier: the namespace is a
separate field and is compared exactly, so a grant never covers another
namespace. The grant's `function_id` is compared exactly too: an approval
prompt stores the held call's own id, and a `*` in it is a plain character (a
grant for `shell::*` allows a call to `shell::*`, never `shell::exec`). A glob
belongs in an `allow` rule or an auto-mode `add-always-allow` entry, both
written by an operator. A grant stored before namespaces existed
covers only the namespace a call without `namespace` runs in. Modes are
unchanged.

## Who decides

The engine stamps every call with the name of the connection that made it
(`caller.worker_name`). On iii 0.27.1, `iii call` arrives as `iii-cli:call`.
A page the console hosts, calling through the browser SDK, arrives as
`browser:` and eight hex characters (`browser:93d38f18`), and the suffix is
new with every connection, a reload included. An agent's call arrives as the
worker that runs the agent: `harness`, `mcp-server` or `mcp-apps`. A call
the harness's hook holds names `harness` as the worker that put it in the
inbox.

The functions that decide for a person (`approval::resolve`,
`approval::approve-always`, `approval::set-mode`, `approval::add-always-allow`,
`approval::remove-always-allow`, `approval::clear-settings`) accept only a
caller the configuration's `deciders` names, and answer anyone else
`approval/not_a_decider` without changing anything. So does
`approval::get-pending` with `full_arguments: true`.

- **The default is `["iii-cli:call"]`.** A decision is made with
  `iii call approval::resolve …` from a terminal that reaches the engine, not
  in the console, whose pages have no stable name to list.
- **A prefix entry** ends in `:` and admits every name that starts with it.
  `browser:` lets the console decide, and with it every page the console
  hosts, any worker's page among them. It is never a default: an operator
  writes it on purpose, and the gate logs a warning at start and on every
  reload while one is set.
- **Agents' own connections never decide.** `harness`, `mcp-server`,
  `mcp-apps` and `iii-engine` are refused whatever the list says, and a list
  that names one is refused as a whole.
- **An agent with a shell is a CLI.** An agent that can run `iii` from a
  shell that reaches the engine (the `claude-code` worker, with its iii
  context on, lets its agents run `iii *` without asking) calls as `iii-cli:call`, the real CLI, and so
  decides under the default list. A `browser:` entry likewise admits a
  console page an agent opens through a browser-automation worker. The gate
  cannot tell these from a person: keep agents' shells and browsers off the
  engine wherever the list names those connections.
- **A call without a caller name is refused**; call again. A client that
  calls before the engine knows its connection's name can arrive without one.

A name says which connection made a call, not who made it. A worker can
connect under any name that is free, and `iii-cli:call` is free whenever no
`iii call` is running, so `deciders` keeps agents and other workers' calls
away from the six decision functions, not a worker set on impersonating the
CLI. It does not cover trust a worker can change another way, under its own
name: `configuration::set` on this worker's entry (mode defaults, rules,
`always_ask`, `deciders` itself) and `state::set` on the settings scope
(mode, grants). Keep those away from workers you do not trust as you would
a decider. What binds a decision to a person today is whatever keeps others off the
connections the list names: for the default, who can run `iii call` against
the engine. To bind a decision to a device instead, set `decider_keys`
([Signed decisions](#signed-decisions)).

`approval::gate` records which worker put each call in the inbox as
`held_by` (`harness` through its hook). Only a call the harness's hook held
gets the gate's own copy, and with it receipts and `held_by_gate: true`; a
record another worker puts in the inbox by calling `approval::gate` shows
`held_by_gate: false` and its caller's name, and cannot replace the copy of a
call the harness holds. `held_by_gate: true` says the harness ran its hook
for the call, not that an agent's turn made it: any worker may call
`harness::function::call`, which runs the hook for the session and
arguments it names. A worker that does so many times can fill the gate's
10 000 copies and push out the oldest, so those calls lose their receipts
and fail closed; it cannot forge one.

The gate keeps the whole arguments of a held call out of its own surface:
`approval::gate`, `approval::get-pending`, `approval::receipt::consume` and
`approval::challenge` are registered so that nobody may observe them, and
the gate turns off the SDK's trace payloads (`III_DISABLE_TRACE_PAYLOADS=1`,
unless set otherwise). That covers the gate's functions and traces, not the rest of the engine:
the harness's own `harness::hook::on-pre-call` can be observed by any worker,
`approval::filesystem-access-watch` receives a call's arguments and result
and stays observable, and the policy function and a describer are sent the
arguments by design. The two purges, `approval::on-turn-completed` and
`approval::on-session-deleted`, run only for an event the engine delivers
through the gate's own observers of `harness::on-turn-completed` and
`session::on-deleted`: a direct call, one through an observer another worker
set up, and one through the gate's observer by the source's host are refused.
One direct call is taken: `approval::on-session-deleted` from a connection
named `harness`, since `harness::delete-session-tree` purges a session here
before it deletes it, and stops the deletion when it cannot. The gate knows
that caller by its name alone: a worker connected as `harness` while the
harness is away, or in another namespace, can purge any session. The harness's
own record of a deletion would prove no more, since anything with `state::set`
can write one. The two events are private to the harness and session-manager
only while those are the ones registered: a worker that registers one while
its owner is away can make purges run too.

A purge forges nothing, and the holds and receipts it drops fail closed. A
session purge also clears the session's settings, so a session that still
exists goes back to `default_mode`: looser, when it was stricter than that.

A record of another kind under the key of a call the gate holds (a
folder-access request) shows `held_by_gate: false` while the gate has its
copy. `approval::filesystem-access-watch` takes a report only from the
harness, and turns a held call's record into a folder request only when the
harness reports that call and a person has already allowed it (the record is
marked approved), so a folder prompt never releases a call nobody approved.
A floor-denied `approval::gate` call retires a held call's record only when
the harness reports that call: with the gate's copy, the same turn,
function, namespace and arguments; without one (a restart, an old hold), the
turn, function and namespace the record names. While the gate holds its copy,
`approval::resolve` refuses an `allow` (`approval/invalid_payload`) of a
record that no longer agrees with it; a `deny` still settles it.

A surface can bind its `allow` to the call it showed, with or without
`decider_keys`: `expected: { "pending_at": <the record's>, "arguments_digest":
<the digest of the arguments as approval::get-pending shows them whole> }`
(the same value as a challenge's shown `arguments_digest`). The allow is then
refused (`approval/invalid_payload`, saying the call changed) unless the
stored record's `pending_at` is that one and the digest of the gate's own
copy of the arguments, credential values hidden, is that one; a call the gate
holds no copy of never matches. A folder request has no arguments and no copy:
it is matched on `pending_at` alone, and `arguments_digest` may be left out
(for a function call it is required). `expected` may also give the record's
`kind` as shown; an allow of a record of another kind is refused, and so is
one of a record that is not a function call while the gate holds its copy
of a function call under the same ids (a held call rewritten in the state
worker as a folder request). A `deny` ignores it. Under keys the
signature covers `expected` too, as part of the request. Whatever `expected`
checked against is what the receipt comes from: a copy that changed after the
check issues none.

Any client that decides for a person needs its connection's name in
`deciders`: the `telegram-bot` worker's buttons call `approval::resolve` and
`approval::approve-always`, and get `approval/not_a_decider` under the
default. Listing it makes whoever can make it call `resolve` a decider,
through its webhook too when no secret is set.

So the gate's boundary is agents and honest workers: an agent's own
connection never decides (one that runs the CLI is the CLI, above), another
worker's ordinary calls never decide, and a worker's mistake or crash never
releases a call or issues a receipt. A worker on the engine is trusted.
Connections to the engine as a worker are not authenticated per worker, so a
worker set on it can connect under a name it does not own, write state and
change settings. It can also release a held call with no person at all, by
calling `harness::function::resolve` itself or by marking the inbox record
approved in the state worker before the harness asks again: only a function
that consumes a receipt refuses such a call, since no receipt was issued.
Authenticating each worker's connection is the engine's to do, and until it
does, nothing in this worker can stand in for it.

### Signed decisions

A name in `deciders` says which connection made a call, and any process that
reaches the engine may choose that name. With `decider_keys` set, a decision
also needs a signature by one of those keys over exactly that decision, made
on the device that holds the key.

The keys are read only from a file the gate pins at start, `--pinned <file>`
(it may be the `--config` seed): anything that can `configuration::set` the
gate's entry could otherwise remove them. From that file the gate also pins
the base of its floor: `never`, `always_ask` and `ask_each_time` are the file's lists plus
whatever the stored entry adds, so a stored entry can tighten the floor and
never loosen it, and a `decider_keys` it names is ignored. The `policy`
is pinned the same way, the file's or none, since a policy function is sent
every call's arguments. Changing the keys,
loosening the floor or changing the policy takes a new file and a restart. A pinned file that
does not load stops the gate, and so does one that pins nothing (no keys and
no floor; a policy alone does not count), one with a top-level key no configuration has (a typo such as
`decider_key`), and one with a `${VAR}` in what it pins: unlike a seed, a
pinned file is read as written, not env-expanded. Under `--pinned`,
nothing about the stored entry stops the gate at its next start: not a value
that does not parse or validate, nor one that makes registering or reading
the entry fail (an unset `${VAR}`, a value written under another schema, one
that expands past what a reply may carry, one too deep for the reply to be
read, an entry moved away). Anything that can `configuration::set` or
re-register the entry could write one. Any such failure is logged and the
gate runs on the pinned file over its seed (`--config`, else the built-in
defaults), and keeps trying to register and read the entry (after 30 s,
doubling to 5 min), applying it through the pin the first time it can be
used; a running gate keeps what it had. A configuration worker that is down at start is the same case:
the gate starts on the pin. Either way `approval::pinned` says so in
`stored_entry_refused`, and the logs too, by the kind of failure only, since
the value can hold expanded environment values: `value refused (<kind>)` when
the value does not parse or validate or the configuration worker will not
read it because of what is stored, `not read (<kind>)` when the entry could
not be read at all. Without `--pinned` any such
failure stops the start, as before. A running gate whose reload cannot read
the entry (a timeout, a worker restarting) keeps what it had and tries again
the same way, after 30 s, doubling, until the entry is applied, which clears
the note; one such retry runs at a time. Once an entry has been applied (at
start, by a reload or by a retry), a gone entry is waited for: nothing is
registered, the floor it ran on stays, and the note reads `still not applied
(the entry it ran on is gone and no entry is stored)` until an entry is stored
again (after a configuration worker restart that lost it, that takes a
`configuration::register` of the entry or a restart of the gate first). A reload that finds a value it
refuses keeps what it had until the entry next changes. A seed that does not
load, with an entry that cannot be read or with nothing stored, starts the
gate on its pin over the built-in defaults,
registering nothing (that could seed the defaults) until an entry is seen
stored; `stored_entry_refused` says which (`at start: not read (<kind>)`,
`at start: the seed did not load and nothing is stored (<kind>)`). Without
`--pinned` either stops the start. `approval::pinned` reports what it pinned (the
public keys without their comment, the floor lists and the policy), for a deployment to check against its file.
Without `--pinned` there are no keys and the floor is the stored entry's.

```yaml
# the pinned file (for example the seed): its keys, never, always_ask, ask_each_time and policy are pinned,
# its other keys are left to the stored entry
ask_each_time:
  - browser::navigate
decider_keys:
  - id: laptop
    public_key: "ecdsa-sha2-nistp256 AAAA… laptop"   # a Secure Enclave key
  - id: token
    public_key: "sk-ecdsa-sha2-nistp256@openssh.com AAAA… token"   # a FIDO2 key
    user_verification: true    # default: the token must verify the person too
```

1. Ask for a challenge with the decision you will send:
   `iii call approval::challenge --json '{"function_id":"approval::resolve","request":{"session_id":"s","function_call_id":"c","decision":"allow"}}'`.
   The answer holds a `nonce`, an `expires_at` (a wall-clock estimate two
   minutes on; the nonce's own expiry runs on the gate's uptime), and the
   exact `message` to sign.
2. Sign the message in namespace `approval`:
   `printf %s "$message" | ssh-keygen -Y sign -n approval -f ~/.ssh/your_key > sig`.
3. Send the decision with `"signature": "<the SSHSIG text>"` and
   `"nonce": "<the challenge's nonce>"` added.

The message is canonical JSON showing the decision function, the request
itself (what you will send, without `signature` and `nonce`) and, for
`approval::resolve`, the call's function, namespace and kind and a folder
request's folder, so a decider's client can show what is signed. Through the
nonce it also binds what it does not show: for `approval::resolve`, the
gate's own copy of the call (its turn, namespaces, arguments digest and when
it was held) and the whole stored record. While keys are set, a signed allow
of a call the gate holds no copy of is refused, since only the stored record,
which a state write can change, would say what runs; a deny still settles
it. The gate has no copy after a restart, for a call held longer than a day,
and once 10 000 newer holds pushed it out (any process taking the harness's
name can hold calls, so it can do that on purpose and leave signed allows
refused until the agent asks again). A resolve checks the signature against
the record it read and acts on, and a receipt comes only from the copy the
signature was checked against, so a record or copy changed since the
challenge refuses it. So a signature cannot be spent on another call,
another request, or twice: a challenge lasts two minutes and is spent by the
first decision whose signature holds (two minutes of the gate's own clock,
which does not run while the machine sleeps). The gate keeps nothing for a
challenge it issues (the nonce carries its expiry, on the gate's own clock,
and a MAC, under a secret drawn when the gate starts, over what it binds),
and records only a decision that verified, so a caller without a key can
neither fill its memory nor spend another's challenge, and no change of the
wall clock brings a spent one back; a restart voids the challenges not yet
answered. A signature counts only as the kind of signature its configured
key makes, whatever the signature says it is. Every decision function
(`approval::resolve`, `approve-always`, `set-mode`, `add-always-allow`,
`remove-always-allow`, `clear-settings`) refuses a call without a valid
signature with `approval/not_a_decider`, so the gate's own decision functions
take no decision, and the gate issues no receipt, for a process that does not
hold a key. `approval::challenge` is open only to a caller `deciders` names,
and only while `decider_keys` is set.

What the keys do not cover, and whether the gate could:

- **`harness::function::resolve`.** Its `execute` releases a held call and
  resumes the hook chain after the holder, so the gate is not asked again:
  any worker that can call it runs a held call with no decision, and may add
  folders for it (`fs_scope.grants`); its `deliver` hands the agent a result
  of its own making for a held call. The gate cannot close this; the harness
  (releasing only for the worker that held the call) or the engine (who may
  call it) can.
- **The settings state.** "Approve always" grants, which lift an
  `always_ask` hold for one function (but never `ask_each_time`), and session modes live in the state
  worker, and the gate trusts what it reads there, so a worker that writes
  that scope can grant itself past `always_ask` (never past `ask_each_time` or `never`, and a
  spend or send still needs a receipt). The gate could close it only by
  authenticating each record with a key that outlives its process; the
  engine can, by who may write the scope.
- **The approval mark.** A record stored with `approved: true` no longer
  lets anything through by itself: the gate lets a redelivered call pass
  only when this gate process marked that very call approved (closed in the
  gate).
- **The stored entry.** It cannot change the keys, remove from the pinned
  floor or set the policy, which is sent every call's arguments (closed in
  the gate); it still sets `deciders`, rules and the mode for new sessions,
  which decide what lies outside the floor.
- **Who is seen deciding.** The decision functions can be observed, so an
  observer can send a signed decision it saw again, under another name,
  before the decider's own arrives. The decision is the same one the key
  signed; the log then names the other caller, and the decider is told the
  challenge was already used.
- **Reading.** `approval::list-pending` and `approval::get-pending` (with
  `full_arguments: true`, the whole arguments of every held call) need only
  a name `deciders` admits, which any process can take.

Keep `harness::function::*`, writes to the state worker and
`configuration::set` away from untrusted workers by the engine's own means.
For agents, put them in the pinned `never` (`harness::function::*`,
`state::*`, `configuration::*`), which no mode or stored entry lifts; the
keys make the gate's decisions the decider's.

- **Keys:** Ed25519 and ECDSA P-256, plain (a key kept in a Secure Enclave,
  whose device asks for Touch ID) or FIDO2 (`sk-ssh-ed25519@openssh.com`,
  `sk-ecdsa-sha2-nistp256@openssh.com`). A FIDO2 signature must say the person
  touched the token, and, unless `user_verification: false`, that the token
  verified them (create the key with `ssh-keygen -O verify-required`). A plain
  key carries no such flags; its device decides how it asks.
- **Who may change the keys:** whoever writes the pinned file and restarts
  the gate. The keys protect against agents, console pages and callers on
  the bus; they do not protect against code running on the server as the
  gate's own user, which can overwrite the pinned file or the binary and
  kill the gate.
- **Ids:** a new hold's session and call ids must be ASCII letters, digits,
  `_`, `.`, `:` and `-` (the gate denies a call with any other), so no id a
  record is stored under reads as a command or an escape wherever it is
  printed. A record written straight into the state worker can still carry
  any id: a client prints ids quoted and refuses to answer the odd ones.
- **What a client can check:** the message's `held` names the call's
  function, namespace, kind and folder, and `arguments_digest`, the digest
  (`sha256:` of the canonical JSON) of the arguments as `approval::get-pending`
  shows them whole, credential values hidden, so a client can recompute it
  from what it displayed. Numbers are written as `serde_json` writes them:
  an integral value within 2^53 as an integer (`2.0` as `2`, `-0.0` as `0`),
  any other float in the shortest form that reads back, a plain decimal from
  1e-5 up to below 1e16 (`0.00001`, `123456789012.25`) and an exponent
  outside it, with `+` on a positive one (`1e+21`, `1e-6`). A resolve's answer has `floor_refusal` when the
  floor turned an allow into a refusal.
- **With no keys** a decider's name is enough, and a `signature` or `nonce`
  sent anyway is ignored. Two things changed for everyone: an allow of a
  record that is no function call is refused while the gate holds a copy of
  a call under that key, a decision with a malformed request is refused as
  `approval/invalid_payload` after the decider check, and a stored
  `approved: true` the gate process did not set lets nothing through.

## Approval receipts

No function can tell from its call whether a person allowed it: a call
`approval::resolve` released arrives exactly as one an `allow` rule, a grant
or mode `full` let through. Finding the call in `approval::list-pending` is not
approval either: the record is there while the person is still deciding. A
function that spends money or sends something on a person's behalf asks
instead, from inside its handler:

```bash
iii call approval::receipt::consume session_id=s_1 function_id=pay::send \
  arguments='{"to":"a","amount":10}'
# → { "approved": true, "decided_at": 1765400000000 }   the first time
# → { "approved": false, "refused": "used" }             again while it runs
# → { "approved": false, "refused": "no_allow" }         once it has returned
```

- **Who issues one.** Only `approval::resolve`, for a held `function` call a
  person allows and the floor does not refuse, just before it asks the harness
  to release the call; the harness runs the function during that call. The
  gate withdraws the receipt when the harness call ends, worked or not, or
  when the gate stops waiting for it (the SDK's default 30 s), so the function
  must ask first thing in its own run. A `deny`, a floor refusal, a grant
  (`approved_always`), mode `full`, an `allow` rule and a policy `allow` issue
  none. "Approve always" releases the held call through `resolve`, so that
  call has one and the later calls the grant lets through do not.
- **Where.** In the gate's memory, keyed
  `<session_id>/<function_id>/<arguments_digest>`, never in the state worker:
  a state scope is writable by anything that can call `state::set`, so a
  receipt there could be forged. A receipt lives one harness call; a gate that
  stops loses its receipts, which refuses the calls in flight. Turn
  completion and session deletion drop any left over.
- **`consume`.** Takes `{ session_id, function_id, arguments, namespace?, nonce? }`
  (`session_id` is the harness's `__harness_session` metadata stamp;
  `namespace` is the one the function runs in, absent for the implicit one)
  and answers `{ approved, decided_at?, refused?, consumed_at?, signature? }`
  (the last two when signed, see [Signed receipts](#signed-receipts)), where `refused` says why
  not: `no_allow` (no person's allow of this function in this session is in
  flight), `used` (an earlier consume took the receipt for these arguments in
  this namespace while its release still runs; once the release ends the
  answer is `no_allow`) or `arguments_changed` (a person allowed this
  function in this session with other arguments).
  Under one lock it digests
  `arguments`, finds the receipt, checks the namespace and removes it: of any
  number of racing consumes, one answers `true`. Each allow issues its own
  receipt, so two allowed calls with identical arguments in one session are
  answered once each. A call from an agent's worker (`harness`,
  `mcp-server`, `mcp-apps`) or an observer delivery answers `no_allow` and
  takes nothing; any other caller can spend a receipt (and so refuse a
  call), never make one.
- **The digest.** Taken at hold of the whole arguments as the gate saw them,
  and kept only in the gate's memory: `sha256:<hex>` of their JSON with
  object keys sorted by UTF-8 bytes, no whitespace, an integral number within
  ±2^53 written as an integer (`1.0` as `1`), every other number, string and
  literal as `serde_json` writes it, after leaving out a top-level
  `_caller_worker_id` (the engine adds it to every payload it delivers, so
  a function can pass what it received as is). `{"b":1,"a":[1.0,2]}` and
  `{"a":[1,2],"b":1.0}` have one digest; a changed value does not. It is of
  the arguments before redaction and is not salted, so a short secret among
  otherwise visible arguments could be guessed from it: it is never stored in
  the state worker, shown in the inbox or sent to notification observers.

A function that wants "a person approved exactly this" goes in `always_ask`,
so every call to it is held in every mode, and refuses unless `consume`
answers `approved: true`; calls an "approve always" grant lets through are
then refused too. `consume` answers `false` when the function's arguments are
not the ones the gate held: a later `pre_call` hook changed them, or the
harness stamped them at release (it re-stamps `fs_scope` on `shell::*` /
`coder::*` calls, so a folder grant made while the call waited changes
them). A hook that holds the released call again releases it after the
receipt is gone.

**What a receipt rests on.** At hold the gate keeps its own copy of the call
in memory: the arguments it intercepted, whole, their digest, their excerpt,
the summary, whether the excerpt is complete and which worker held it. The
first hold of a call the harness's hook makes keeps its copy (only those get one); another `approval::gate` call for the
same id does not replace it. A receipt is issued only from that copy, for its
digest, and only while the pending record in the state worker still names the
same turn, function and namespace, so a record rewritten to another function
issues none, and one rewritten to show other arguments changes nothing a
receipt covers. Where an `allow` must echo the namespace, the gate reads the
namespace from its copy too. The inbox (`list-pending`, `get-pending`) shows
the excerpt, the summary, `arguments_complete` and `held_by` from the copy and
marks each `function` record `held_by_gate: true` when the gate holds it
(`false` otherwise; a stored value is never read), so what a person reads is
what the receipt vouches for.

The excerpt clips long strings, collapses deep nesting and hides values under
credential-named keys, while the receipt covers the whole arguments.
`arguments_complete: false` says the excerpt is not the whole of them;
`approval::get-pending` with `full_arguments: true` then returns them whole as
`arguments`, with only the credential-named values hidden, to a caller in
`deciders`, for a call the gate holds.

A gate that restarted has no copy: a person's allow still releases the call,
without a receipt. Copies are dropped a day after the hold, and past 10 000
held calls the oldest goes; such a call is like one held before a restart.
What remains: the harness runs the arguments in its turn record, in a public
state scope, so anything that can write state can swap them, and `consume`
then refuses (`arguments_changed`). Keep `state::*` writes away from agents,
as `always_ask` already needs (see [Permission model](#permission-model)).
Receipts and copies live in one gate process, so run one gate per engine.

**Summaries.** A function can register engine metadata
`approval_describe: "<function id>"` naming a describer under its own prefix
(`pay::describe` for `pay::send`; one under another prefix is ignored). The
prefix is a name, not proof of who registered it: a describer id the
function's own worker never registers can be registered by another worker,
which then gets the arguments. When
the gate holds a call to it, it calls the describer with `{ arguments }`
(whole, unredacted) in the call's namespace, waits what is left of the hook's
budget and at most 500 ms, and stores the reply's `summary` string, made one
line and clipped like a policy reason, as `summary` on the pending record (and
so on `approval::on-pending-created`). A failure, a reply without one or no
answer in time means no summary, never a deny. The summary goes wherever the
record goes, notification channels included: a describer must not repeat
secrets.

### Signed receipts

With the gate down, any worker that registers `approval::receipt::consume`
first answers in its place, and can answer `approved: true`. A signed
receipt makes the gate's answer one no other worker can make.

Start the gate with `--receipt-key <path>`, an Ed25519 private key in PKCS#8
PEM, as `openssl genpkey -algorithm ed25519 -out receipt-key.pem` writes it.
A key file that does not load stops the gate at start. Without the flag there
is no key and every answer is as above. The gate never logs the key or any
part of it. `approval::pinned` reports the public half as SPKI PEM text
(`-----BEGIN PUBLIC KEY-----` …) in `receipt_key`, present only when a key is
loaded; a deployment gives workers that public half (`openssl pkey -in
receipt-key.pem -pubout`) and checks the report against the file it gave them.
The key file is the server's filesystem boundary, the same as the decider keys.

A function sends `nonce`, a fresh value of its own, 16 to 128 characters of
`[A-Za-z0-9_-]` (any other shape is refused as `approval/invalid_payload`).
When the answer is `approved: true`, a nonce was sent and the gate has a key,
the answer also carries:

- `consumed_at`: when the receipt was taken, integer milliseconds;
- `signature`: standard base64 (with padding) of the 64-byte Ed25519
  signature over the UTF-8 bytes of the canonical JSON (the digest's form
  above: keys sorted by UTF-8 bytes, no whitespace) of

  ```text
  {"v":1,"nonce":"<nonce>","session_id":"<session_id>","function_id":"<function_id>",
   "namespace":<the request's namespace, or null>,"arguments_digest":"<digest of the request's arguments>",
   "approved":true,"consumed_at":<the same integer>}
  ```

  each value as the request sent it, the digest taken as above (so without
  a top-level `_caller_worker_id`).

A refusal carries no signature, nor does an approved answer without a nonce
or from a gate without a key. A function that takes only a signed answer
sends `signed_only: true` with its nonce: a gate that cannot sign it (no key,
or no nonce sent) then refuses as `unsigned` before it takes the receipt, so
the person's allow is not spent on an answer the function would refuse. A function that checks signatures refuses
unless the signature verifies against the public half it was given, over
exactly that payload with its own nonce, session, function, namespace and
arguments.

Only those fields are signed: `decided_at` and `refused` are the answerer's
word. `namespace` is the one the request named: a consume that names none
takes the receipt of a call held in the implicit namespace, whichever that was
for the call, and is signed `null`, so a signature binds the namespace only
for a function that names it. The key file is read once at start; the gate
warns when others than its owner may read it.

A client checks its canonical form and verifier against this fixture. Key:
the Ed25519 seed `000102…1e1f` (the bytes 0 to 31), PKCS#8 body
`MC4CAQAwBQYDK2VwBCIEIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f`, public
half `MCowBQYDK2VwAyEAA6EHv/POEL4dcN0Y50vAmWfk1jCbpQ1fHdyGZBJVMbg=`. A consume
of `{"to":"a","amount":10}` for `pay::send` in session `s_1`, no namespace,
nonce `n0nce_fixture-0123456789`, consumed at `1765400000000` signs

```text
{"approved":true,"arguments_digest":"sha256:7c56e729164a8d612635682801cc7c48cbc87bb7684483b483d4d329c68de502","consumed_at":1765400000000,"function_id":"pay::send","namespace":null,"nonce":"n0nce_fixture-0123456789","session_id":"s_1","v":1}
```

as

```text
4rW8DG0FZT/jpxJf21DoG91KAzPRliHcVe6AKie8sO4VL8D6e2iJsHNiD/pVmU8hYUUdWbeYqaZZiuc4Vrc2CA==
```

`src/receipt_key.rs` pins the same constants.

## Event functions

Both are private functions: only this worker calls them, anyone may observe
them, and each handler returns the event it is called with. Neither takes
args; observers select events with filters on the event's fields. The worker
calls each function only while something observes it. iii delivers each call
to every observer whose filters match: fire-and-forget, at-most-once (drops
are counted per function and reason) and unordered. Reconcile with one
`approval::list-pending` call after a restart or a gap.

| Function | Args | Called when | Event (`input` and `output`) |
|---|---|---|---|
| `approval::on-pending-created` | none; filter on `input.session_id`, `input.session_metadata.<key>` | a call was held and its inbox record written (async, off the hook's hot path) | `PendingApprovalRecord & { status: "pending" }` — redacted args, `arguments_complete`, `held_by`, the describer's `summary` when there is one, session context: self-sufficient for notification copy |
| `approval::on-pending-resolved` | none; filter on `input.session_id`, `input.session_metadata.<key>` | a pending call left the inbox (exactly once per record) | `PendingResolvedEvent { session_id, turn_id, function_call_id, function_id, outcome: "allow" \| "deny" \| "aborted", reason?, session_metadata?, resolved_at }` — `reason` is the operator's, on deny |

A multi-tenant notification worker observes only its own sessions by
filtering on the record's denormalized `session_metadata`, and reads the
event from the envelope's output with `capture: ['output']`:

```ts
iii.observe(
  {
    function_id: 'approval::on-pending-created',
    filters: { 'input.session_metadata.owner': { $eq: 'u_1' } },
    capture: ['output'],   // the target reads the event as payload.output
  },
  'notify::approval-requested',
)
```

```rust
iii.observe(
    Source::function("approval::on-pending-resolved")
        .filters(json!({ "input.session_id": { "$eq": session_id } }))
        .capture([Capture::Output]),
    "notify::approval-cleared",
);
```

The worker calls each function only while something observes it.

## Folder-access grant watch

When a `shell::*` / `coder::*` call fails with a jail-scope error (`S215`,
`S220`, `C215`, `C220`) whose message carries a `filesystem_access_request=<json>` tail,
`approval::filesystem-access-watch` (a `post_call` hook, observed with
`on_error: "fail_open"` so a crashed/absent watch never turns an
already-decided result into a stuck call) converts the failure into a
`kind: "filesystem_access"` pending record instead of letting the raw denial
reach the model. The record's
`access_request: { requested_root, attempted_path, error_code }` is what the console
shows: "allow access to `requested_root`?".

Before holding, the watch stands down (delivers the original error, no
prompt) whenever:

- the offending dir **is** the session's own workspace (`metadata.working_dir`)
  or under it — that is a harness stamp hole, not something a grant fixes;
- the harness already reports a durable grant covering the dir
  (`harness::filesystem::grants`) — shell rejecting anyway is a store/stamp
  skew, not something a re-ask resolves. This holds only for a call in its
  implicit namespace: the harness stamps a stored grant on those calls only,
  so a call in another namespace is asked for the folder again;
- the user already **denied** this dir earlier in the session
  (`approval_filesystem_access_denied/<session_id>`);
- the call has already been re-asked `grant_reask_limit` times (default `3`,
  configurable — see below);
- the harness doesn't implement the workspace-grant control plane at all
  (`harness::filesystem::grants` fails) — the watch stands down entirely
  rather than looping.

Resolving a `filesystem_access` record's `allow` decision takes an additional
`grant_scope` (`once` | `session` | `always`, default `once`):

| Scope | Effect |
|---|---|
| `once` | The release carries `extra_roots: [dir]` — trusted for just this one call. |
| `session` | `harness::filesystem::grant` first (durable for the rest of the session), THEN release with no `extra_roots` — the harness stamps the grant on every subsequent call itself. Falls back to `once`-style `extra_roots` if the grant call fails, so the user's click still works. |
| `always` | Same as `session`, PLUS a best-effort append of `dir` to the `shell` deployment configuration's `fs.host_roots` (`configuration::get`/`configuration::set {id: "shell"}`). A persist failure is logged and never blocks the release. |

For a call held in another namespace, session and always last one call: the folder grant never reaches this namespace's shell or session roots.

`deny` records the dir in `approval_filesystem_access_denied/<session_id>` (so the same
session won't be re-asked about it again) before delivering a denial whose
default reason mentions folder access specifically (`"user denied folder
access to <dir>"` unless the operator supplies their own).

**Degraded modes** — the watch is entirely additive and fails toward "do
nothing, deliver the original error":

- **No shell `filesystem_access_request` support** (older shell/coder): the ladder never
  finds a hint, so `filesystem-access-watch` never holds — behaves as if it did not
  observe the hook at all.
- **No harness workspace-grant control plane** (older harness): the
  "already granted?" check fails, so every candidate stands down — no holds,
  no prompts, just the original error.
- **Harness/console down when the hook fires**: `on_error: "fail_open"`
  delivers the original error unchanged; nothing is stuck.

## Configuration

The whole config — runtime wiring **and** deployment approval defaults — lives
in the single engine configuration entry **`approval-gate`** (operator-edited
through its explicit form in the Console's global Settings modal; reactive reload, no polling). There is
**no committed `config.yaml`**. On first boot the worker seeds the entry with
the built-in defaults (including `rules`) so the editor is pre-filled; existing
stored values are never overwritten except to add a missing `rules` field.

```jsonc
{
  "default_mode": "manual",        // manual | auto | full — sessions with no stored settings
  "rules": [                       // first match wins; no match → hold
    "!approval::*",
    { "function": "state::get", "action": "allow", "modes": ["auto"] }
  ],
  "grant_reask_limit": 3,          // approval::filesystem-access-watch re-asks per held call before standing down
  "policy": {                      // optional; absent or null → a call no rule matched holds
    "function_id": "policy::check_permissions",
    "timeout_ms": 2000             // default 2000, at most 3999; a slower answer denies the call
  },
  "never": ["secrets::*"],         // denied in every mode; no grant lifts it (default [], at most 4096, each at most 512 characters)
  "always_ask": ["shell::*"],      // held in every mode unless "approve always" (default [], at most 4096, each at most 512 characters)
  "ask_each_time": ["browser::navigate"], // held in every mode; "approve always" cannot lift it
  "deciders": ["iii-cli:call"],    // who may decide (default); see "Who decides"
  "decider_keys": []               // read only from the --pinned file; a stored value is ignored. See "Signed decisions"
}
```

Put `ask_each_time` in the file passed to `--pinned` to require a separate human approval for every matching call, even when a rule allows it or the session is in `full` mode. A pinned list stays in force if `configuration::set` drops it. `approval::approve-always` refuses a match with a message to approve this call instead. The call remains pending for a separate decision through `approval::resolve`.

`policy.timeout_ms` counts against the gate hook's own 5 s budget
(`harness::hook::on-pre-call`, `fail_closed`): after the policy answers
`needs_approval`, the gate still reads the session and writes the pending
record before it can return `hold`, and past 5 s the harness denies the
call. The gate keeps one deadline for the whole hook: the session read gets
what is left of the 5 s after time is kept back for the write, at most 1 s;
when nothing is left the call is denied (`gate_unavailable`) and no record
is written. So `timeout_ms` must be below 4000 (the schema's `maximum` is
3999), and the default is 2000. An empty `policy.function_id`, an `approval::*` one (asking
`approval::evaluate` would ask the policy again, without end), or a
`timeout_ms` of 0 or of 4000 and more is refused like any other invalid
value: boot fails, and a hot reload keeps the last good configuration.

`configuration` is a **required boot dependency**: the worker registers the
schema and fetches the authoritative value at startup, and a failed
register/fetch aborts boot (the gate must run on a known, authoritative policy
surface, never a guessed one). When no value is stored yet the built-in
defaults above are seeded and used. **Every field hot-reloads on
`configuration::set` — nothing requires a restart**.

## Agent exposure

Deny **all** `approval::*` and `configuration::*` functions to in-run agents:
`resolve` would let an agent approve its own held calls, the settings RPCs
are self-escalation, and a configuration write can rewrite the gate's own
entry. The gate backs up only part of this: its `human_only_function` rule
denies every `approval::*` call, in every mode, and while `never` or
`always_ask` lists anything it denies the `configuration::*` writes
(`set`, `ensure`, `register`, `migrate`) in every mode as well. Without a
floor, a `configuration::*` call goes through the ladder like any other
function, so mode `full`, a grant, an `allow` rule or the policy can let it
through: keeping it off agent allow-lists is then the only defense.
`list_pending` / `get_pending` are read-only and redacted, but they
enumerate held calls **across sessions** — keep them off agent allow-lists
too.

## Local development & testing

```bash
cargo test                                   # lib suites: pure unit + engine-backed handlers
cargo test --test integration               # engine-backed; self-skips without the engine and state binaries
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
./target/debug/approval-gate --manifest      # registry-publish manifest
```

The engine-backed suites spawn a real engine (`III_ENGINE_BIN` or `iii` on
PATH) with its `configuration` worker, run this repo's standalone `state`
worker beside it (`III_STATE_BIN`, built with `cargo build` in `state/`),
register the production surface in-process, and fake sibling RPCs where noted
(`session::get`). With `CARGO_BIN_EXE_harness` pointing at a built harness
binary, `tests/harness_integration.rs` additionally boots the real harness
worker for cross-worker hold / sweep / resolve checks.

Without an engine or a state worker, an engine-backed test does not run: it
says `SKIPPED, NOT RUN` on stderr and passes, so a plain `cargo test` can look
green without them. Under `CI` or with `III_REQUIRE_ENGINE=1` it fails
instead; CI installs the engine and builds the state, queue,
session-manager and harness workers for this crate.

```bash
III_ENGINE_BIN=$(command -v iii) III_STATE_BIN=../state/target/debug/state cargo test
```

## Architecture documentation

Deep documentation lives in [architecture/](architecture/):
[internals.md](architecture/internals.md) for maintainers (evaluation order,
the emit-gate deletion mechanics, lazy seeding, engine facts the code
depends on) and [integration.md](architecture/integration.md) for consumers
(the full function and event contract, the harness handoff, deployment
notes, what not to do).
