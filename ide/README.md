# ide

Run Unix commands, background jobs, and structured filesystem operations from the iii engine, on the host or forwarded into a sandbox microVM.

### Native Windows host runtime

The interactive terminal uses ConPTY and the worker's `ComSpec` (normally `cmd.exe`). Pass an explicit executable and `args` to run another program. Per-call environment overrides cannot select `ComSpec` or change `Path`; Windows environment names are case-insensitive. Ctrl+C initiates worker shutdown. Host cancellation targets the owned child handle, not an arbitrary PID; it does not guarantee termination of descendants. Scoped host exec requiring Landlock returns `S222` before spawning on Windows. A working directory is not a confinement boundary.

## Notice: renamed from `shell`

This worker used to be called `shell`. Only its identity changed, so nothing that talks to it needs to be rewritten:

- worker name, binary, Cargo package and registry entry: `shell` → `ide` (`iii call compose::add worker=ide`, `npx skills add iii-hq/workers --skill ide`)
- source directory: `shell/` → `ide/`; dependents pin `ide` in their `iii.worker.yaml`
- renamed with it (2026-09-17): the console page id, the UI asset scope (`ide/page.js`, `data-iii-ui="ide"`) and the configuration entry are `ide`; a stored `shell` configuration value is carried over to `ide` once on boot
- unchanged on purpose: the `shell::*` function ids (`shell::exec`, `shell::fs::*`, `shell::pty::*`, …), `coder::*` and the `data/shell/` data directory

## Install

```sh
iii call compose::add worker=ide
```

Sandbox-targeted execution and `shell::fs::*` forwarding need the `iii-sandbox` worker; `iii call compose::add worker=ide` does not pull it in. To surface `shell::*` to LLM agents, pair with `iii-directory`:

```sh
iii call compose::add worker=iii-sandbox worker=iii-directory
```

## Skills

Install the `shell` agent skill for Claude Code, Cursor, and 30+ other agents:

```bash
npx skills add iii-hq/workers --skill ide
```

Browse or install every worker skill at once:

```bash
npx skills add iii-hq/workers --list
npx skills add iii-hq/workers --all
```

## Running

The binary needs no required environment variables — it boots against a local
engine with pure defaults. The full operator surface:

| Knob | Default | What it does |
|---|---|---|
| `--url <URL>` / `III_URL` env var | `ws://127.0.0.1:49134` | WebSocket URL of the iii engine. The CLI flag wins over the env var. |
| `--config <path>` | `./config.yaml` | Seed config sent as `initial_value` on FIRST registration only; the stored value wins afterwards (see [Configure](#configure)). |
| `--version` | — | Print the worker version (also registered with the engine as worker metadata). |
| `RUST_LOG` env var | `info` | Log filter (tracing `EnvFilter` syntax, e.g. `RUST_LOG=ide=debug,info`). |

If the engine is unreachable at boot, a pre-connect probe (run detached, so it
never delays startup) logs one ERROR ("engine unreachable at <host>:<port> —
is the iii engine running? Set --url or the III_URL env var...", logging the
resolved host/port rather than the raw URL) and the worker keeps retrying in
the background every 2s — it never exits, so supervised deployments recover
as soon as the engine is up.

A `--config` seed file that exists but fails to parse (for example, one still
carrying 0.6.x keys) aborts boot rather than silently falling back to the
permissive built-in default — see [Upgrading to 0.7.0](#upgrading-to-070). A
genuinely missing file still falls through gracefully to the stored value or
the built-in zero-config default.

## Configure

Settings are managed through the central `configuration` worker. On boot, the shell worker registers its schema (id `shell`) and fetches the live value over RPC — that live value is the authoritative config, not a local file. The optional `--config <path>` flag (default `./config.yaml`) provides the `initial_value` sent on first registration only; once registered, subsequent boots pull the stored value from the `configuration` worker. When the config changes, the worker hot-reloads the security policy and fs backend automatically (see [Hot-reload](#hot-reload)).

The worker refuses to start unless `fs.host_roots` is set, or `fs.allow_unjailed: true` is explicitly opted in, because an unset root exposes the whole host filesystem behind only the advisory denylist.

By default, `mkdir`/`chmod`/`write` reject modes carrying setuid/setgid/sticky bits (the top octal digit, e.g. `4755`) with `S210`, since they are a privilege-escalation primitive when the worker runs as root. Set `fs.allow_special_bits: true` only if your workload genuinely needs them.

```yaml
max_timeout_ms: 120000       # foreground exec hard cap; per-call timeout_ms is clamped to this
max_bg_timeout_ms: 0         # host bg job hard cap in ms; 0 = unbounded (foreground uses max_timeout_ms)
default_timeout_ms: 30000    # applied when the caller omits timeout_ms (code default 10000)
max_output_bytes: 1048576    # 1 MiB; stdout/stderr past this set *_truncated
env:
  inherit: true              # forward the worker's env to children; per-call dangerous keys still blocked
  # a command does not inherit III_URL, III_COMPOSE_NAMESPACE, III_COMPOSE_FILE, III_COMPOSE_DIR or III_CONFIG_NAME (its `iii` finds its own project's engine); pass III_URL in the call's `env` or list the key in allow to hand it one
  # with inherit: false, git over SSH needs SSH_AUTH_SOCK in allow, which gives every child command the agent's keys: add it only if that is intended
  allow: [PATH, HOME, LANG, LC_ALL, TERM]  # forwarded when inherit is false, along with the engine's telemetry opt-outs (III_TELEMETRY_ENABLED, III_TELEMETRY_DEV, CI markers); has no effect on per-call `env` (deny-only — dangerous keys never settable)

# Command policy is deny-only: allow/ask policy lives in the approval-gate.
# denylist_patterns are advisory regex over argv.join(" "), a tripwire for
# catastrophic mistakes only, NOT a security boundary. Command-shaped
# patterns are anchored to argv[0] (tolerating a sudo/doas/nohup/env/timeout
# wrapper) so `grep -rn shutdown src/` is not rejected but `sudo shutdown -h
# now` still is; argument-shaped ones (rm -rf /) stay unanchored. See the
# shipped config.yaml for the full patterns.
denylist_patterns:
  - "rm\\s+-rf\\s+/"
  - "^(\\S*/)?mkfs"
  - "^(\\S*/)?dd\\s+if="

max_concurrent_jobs: 16      # exec_bg past this is rejected
job_retention_secs: 3600     # finished jobs pruned after this

fs:
  host_roots: []             # jail roots for shell::fs::*/cwd; empty = unjailed (the shipped default); first entry = primary
  allow_unjailed: true       # explicit opt-in to running with no jail root (required whenever host_roots is empty)
  max_read_bytes: 16777216   # 0 = unlimited (reads stream; cap bounds caller cost)
  max_write_bytes: 16777216  # 0 = unlimited
  denylist_paths: [/etc/passwd, /etc/shadow]  # primary protection while unjailed; defense in depth once you set host_roots
  allow_special_bits: false  # permit setuid/setgid/sticky bits in mode (default false)
  exec_confinement: "off"    # landlock = a host exec carrying fs_scope writes only under its root, grants, git dir and exec_writable; fails closed (S222) without Landlock
  exec_writable: [/tmp, /dev, ~/.cache, ~/.cargo, ~/.local/share/pnpm, ~/.gnupg]  # extra writable paths for a confined exec; missing paths skipped

sandbox:
  enabled: true              # false -> every target: sandbox call returns S210

commit_messages:             # the Commit panel's Generate button (read live on every call)
  model: null                # router model id ("provider::model" or bare); null = the small model of the `writing` worker, or the chat's model without that worker
  thinking: low              # a level of the model, such as low or max; "default" sends no reasoning override; the `writing` worker has its own setting
  instructions: ""           # free text appended to the prompt, e.g. "Use Conventional Commits"

worktrees:                   # git worktrees made by shell::worktree::create (read live on every call)
  fast_checkout: true        # let a new worktree share its files' disk space with a kept checkout (APFS, Btrfs, XFS)
  keep_free_mb: 10240        # refuse a new worktree (S227) that would leave less than this free on its disk; 0 = off

repositories:                # limits for shell::repository::clone (for clones that start after a change)
  max_size_mb: 51200         # a clone that gets larger, files included, is stopped and deleted; 0 = off
  max_files: 1000000         # one with more is refused before any file is written; 0 = off
  stall_secs: 600            # stopped after so long without any sign of progress; 0 = off
  max_secs: 86400            # the longest a clone may take altogether; 0 = off
  hosts: []                  # the only hosts a clone may go to: github.com (https), ssh://git.example.com (ssh), each with :port if it is not the usual one; empty = every host

code:
  templates:                 # worker templates for coder::list-templates / coder::scaffold-worker
    dir: null                # local templates checkout (repo root or its iii/ dir), read on every call; III_TEMPLATE_DIR overrides
    url: https://github.com/iii-hq/templates.git  # shallow-cloned when dir is unset; III_TEMPLATE_URL overrides
    ref: main                # branch or tag to clone
    cache_dir: data/shell/templates  # clone cache; relative paths resolve against III_COMPOSE_DIR
    refresh_secs: 600        # fetch the clone again after this long (or on coder::list-templates refresh: true)
```

### Zero-config default

With no `--config` file and no value stored in the `configuration` worker, the worker seeds a built-in default on first registration — so it boots with nothing configured (database-style). That built-in default is the shipped [`config.yaml`](config.yaml): unjailed (`fs.allow_unjailed: true`, empty `host_roots`), env forwarded, deny-only exec with a catastrophic-only denylist (kept in sync by a unit test). Unjailed means `shell::fs::*` and `shell::exec`'s per-call `cwd` operate against the real filesystem, confined only by `fs.denylist_paths` — matching `shell::exec` itself, which has never been confinement-based. `coder::*` follows the same policy, keeping the engine workspace cwd + `/tmp` only as relative-path anchors. Set `fs.host_roots` to jail all of them. If the stored value is later nulled, the worker does not silently fall back to this seed: boot fails closed and a hot-reload keeps the last-good config. A config that is *present* but leaves `fs.host_roots` unset (without `fs.allow_unjailed: true`) also fails closed — the failure mode only disappears once you explicitly opt in, one way or another.

Host `shell::exec` is not a security boundary: any interpreter (`sh`, `node`, `python3`) can construct a denylisted token at runtime and bypass the regex. Run untrusted input with `target: { kind: "sandbox", sandbox_id }`, which forwards through the `iii-sandbox` microVM. The denylist still applies on top of either backend.

### Per-call `cwd`, `env`, and `stdin` (host target)

`shell::exec` and `shell::exec_bg` each accept optional fields so an agent can scope a single command to a directory, set specific env values, and feed it standard input without wrapping everything in `sh -lc` (which would blur what the argv actually was):

- **`cwd`** (string): the working directory for this one call. It is confined to the fs jail **exactly** like `shell::fs::*` paths — jail-relative when `fs.host_roots` is set (else absolute), canonicalized, and required to resolve inside a jail root and miss `denylist_paths`. A `cwd` that escapes the jail returns `S215`; one that doesn't exist or isn't a directory returns `S211`/`S210`. Omit it to use the configured `working_dir` (unchanged default).
- **`env`** (object of string→string): per-call environment values. Deny-only, like the exec/fs command policy: a key may be set to **any** value **except** an exec-hijacking key — `PATH`, `IFS`, `HOME`, every `LD_*`/`DYLD_*` variant, and other loader/lookup-path and interpreter startup-file keys (`GCONV_PATH`, `BASH_ENV`, `ENV`, `PYTHONSTARTUP`, `PERL5OPT`, `RUBYOPT`, `NODE_OPTIONS`, …), which are rejected unconditionally. `env.allow` plays **no role** in this gate at all — that list's only job is which vars get *forwarded* from the worker's own environment when `env.inherit` is false (see [Configure](#configure)); it has nothing to do with what a per-call override may set. Variables that make a program load code, run the value as a command, send its traffic elsewhere or read other settings are refused too (the list is in `src/exec/policy.rs`), unless the value only switches them off: an empty one, `/dev/null`, `BROWSER=none`, `GOPROXY=off`, or for a pager, an editor or a password prompt `cat`, `echo`, `true`, `false` or `:`. `NO_PROXY` and `GIT_CONFIG_NOSYSTEM` are free. So `GIT_PAGER=cat` works; a command that needs `PYTHONPATH` says so itself: `command: "env", args: ["PYTHONPATH=src", "pytest"]`. Supplying a dangerous key rejects the **whole call** with `S210` (the offending key is named); the env is never silently dropped. A per-call value overrides the value that would otherwise be forwarded for that key. So an agent can do `NODE_ENV=test` freely, but can never inject `PATH`, `HOME`, or `LD_PRELOAD`.
- **`stdin`** (string): written to the program's standard input, which is then closed (EOF). Use it to feed `tee`, `patch`, `cat`, or any stdin filter instead of a shell heredoc. Omit it and stdin is `/dev/null`.

One variable is the worker's own: `III_STARTED_FROM_SESSION`, the iii session id of the chat a command was started from. Everything the command starts inherits it, so a server it leaves running can be shown with its chat. The harness names the session on an agent's `shell::exec` and `shell::exec_bg`; a page names it for a person in [`started_for`](#background-job-completion-shellon-job-finished). Without a chat, and in a terminal, the variable is not there. A call whose `env` names it is refused (`S210`). It is for showing, and gives one right: that chat's agent may stop the server with `shell::servers::stop-own`. That is safe with a variable any program can write, because a program can only write it for itself and for what it starts: a wrong one gives that program away and no other. An `III_SESSION_ID` the worker itself was started with reaches no command and no terminal either.

All three fields are **host-only**. The `sandbox::exec` protocol does not forward `cwd`/`env`/`stdin`, so a sandbox-targeted call that supplies any of them is rejected with `S210` rather than silently ignoring it. Omit them and behaviour is identical to prior versions.

### A secret for a command (`secret_env`, host target)

`shell::exec` and `shell::exec_bg` take `secret_env`, an object of variable name to reference, for a command that needs a credential the caller isn't given. A secret is entered for one command: `harness::ask::secret` asks the user for it, and the reference it gives works in that call only:

```json
{
  "command": "npm",
  "args": ["publish"],
  "cwd": "/home/me/app",
  "secret_env": { "NPM_TOKEN": "secret://once.00112233445566778899aabbccddeeff" }
}
```

Right before the program starts, the worker asks the [`secrets`](https://github.com/iii-hq/workers/tree/main/secrets) worker for each value (`secrets::resolve`) and puts it into the program's environment. The worker never writes it to the command line, a log, an error or the job's record.

- Up to 8 variables, and only `secret://once.<id>` references. Anything else is refused: a plain value, which the error does not repeat, and the `secret://NAME` of a saved secret.
- The worker that reads the secret is **`ide`**, the name this worker connects under, not `shell`.
- Every other check comes first (denylist, `cwd`, `env`, confinement, a free job slot): a call that is refused reads no secret. If one of several secrets can't be read, nothing runs, and `S223` says which reference it was and why, with the code of the `secrets` worker. A missing `secrets` worker is the same, and so is one that doesn't say in its answer that the secret is for one use (`once`).
- Variables that make a program load code, run the value as a command, send it to an address or read other settings are refused, the same ones as in [`env`](#per-call-cwd-env-and-stdin-host-target); the list is in `src/exec/policy.rs`. It can't know every program: look at the variable's name before you allow a command.
- Host only: a sandbox target is refused with `S210`.
- When an agent's `shell::exec` fails and the end of its output says that a variable with a credential's name (`…_TOKEN`, `…_KEY`, `…_PASSWORD` and the like) isn't set, the result has `missing_secrets: { names, command, args, cwd }`: the variables, and the command as a card for them takes it. It is the program's claim. Only the names come from the output, and only of variables the program was started without. Forms that also mean something else, such as Python's `KeyError: 'NPM_TOKEN'`, don't count. A call from anything but an agent (no `fs_scope`), one with `env` or `stdin`, or one in a chat without a folder has no such field. In the console such a call has the button "Enter NPM_TOKEN", which opens the harness's private card for exactly that command (`harness::ask::secret-for`).
- A `shell::exec_bg` job that is stopped while its secret is read (`shell::kill`, or a stop of its session) does not start: the call returns an error that says so, and its `job_id` is free again. A secret read by then is used up, one that wasn't can still be used. A `shell::exec` call can't be stopped, with or without a secret; it ends with the command or at `timeout_ms`.

The worker sends the command and the variable as `for`, and `secrets` hands the value out only if the same object was saved with it:

```json
{ "command": "npm", "args": ["publish"], "cwd": "/home/me/app", "var": "NPM_TOKEN" }
```

All four keys are always there, as the request wrote them. So a call with `secret_env` needs `args` as a list (`[]` for none) and an absolute `cwd`, and it can't have `env` or `stdin`, which are not part of the object and would change what the command does. One reference goes into one variable. The value is used up once it is read, also when the program then fails.

**The output is scrubbed** before it is cut to `max_output_bytes`, stored or returned, in `shell::exec` and in a job's live and final output. `[NPM_TOKEN]` stands in place of the value, each of its lines of 8 or more characters, their base64 (standard and URL-safe, also inside longer data and wrapped over lines), percent-encoding and JSON form (also with `&`, `<`, `>` or everything outside ASCII written as `\uXXXX`). Output that may be the beginning of a value is held back until the next bytes decide, so a running job can show it a moment later. A value shorter than 8 characters is replaced only as it is, not encoded, and wherever it stands: with the value `42`, every `42` in the command's output becomes the variable's name, and which ones do tells a reader what it is. Don't use short values. When the output ends in the middle of a value, because the program stopped or was killed there, that beginning is replaced too from 4 characters on; 1 to 3 characters of it stay. Inside a longer base64 text, the one character at each end that the value shares with its neighbours stays as well.

**Other commands** could show the program's environment while it runs. So the output of every other host command of this worker is scrubbed too, until about a second after the last process of the program's group is gone. Less is replaced there, so that ordinary text stays: only values of 8 or more characters and their lines, no line that starts with `-----`, no mere beginning of a value, and nothing the user entered in an open field, such as a user name.

The program starts with core dumps off, so that a crash does not write its environment to disk. On Linux, where the system hands crashes to a service of its own, that takes a hard limit for core dumps of at least 1: a worker started with 0, and not allowed to raise it, refuses `secret_env` with `S210`. So does one on a system whose core pattern is a socket (`@…`, from Linux 6.16 on), which gets a dump whatever the limit is, or can't be read.

What it does **not** protect against:

- **The program itself.** It has the value and can do anything with it: send it somewhere, hand it to other programs, or print it reversed, compressed, encrypted, one letter at a time or only a part of it. Allow a command as you would if you typed the secret into it yourself.
- **Output in another form.** The scrubbing knows the forms above and no others, so a program can print the value in another one without meaning to: a shell's `set -x` or `export -p` when the value has quotes or a `$` in it, a hex dump, or output with colour codes or a line break in the middle of the value.
- **Other programs of the same user.** They can read a running program's environment. The value is taken out of what this worker's host commands print, in the forms above only: a command that prints it reversed or encoded in some other way gets it through. It is not taken out of a terminal (`shell::pty`), a file read with `shell::fs::*` or `coder::*`, or a program this worker did not start. A command that notes the value and prints it after the program has ended shows it, too. And if `ide` itself crashes, it no longer knows which values are in use, while the program may run on.
- **A child that outlives the command.** It keeps the value as long as it runs. One that leaves the command's group, as a daemon does, is not waited for.
- **What the command writes.** Its history, logs, caches and settings files stay, with the value if it puts it there, and the IDE's change history can hold them.
- **What changes before it runs.** You allow the words of the command, not the files behind them: a script or a program can be changed in between, and `PATH`, links and wildcards are looked up only when it runs.
- **A crash service** that reads the crashed program itself instead of a core dump.

### Harness session scope (`fs_scope`)

The harness stamps a trusted `fs_scope { root, grants, boundary }` on every `shell::*`/`coder::*` call of a session. What `root` means depends on `boundary`, which the harness's `filesystem_boundary` config picks (`auto`, the default, is `workspace` only while approval-gate's access watch is bound):

- `workspace`: `coder::*`, `shell::fs::*` and an exec `cwd` stay inside `root` plus `grants` (`C220`/`S220` for a path in an allowed root but outside the session, `C215`/`S215` otherwise).
- `configured_roots`: `root` only anchors relative paths and is the default exec `cwd`; `fs.host_roots` is the jail.

What a host `shell::exec`/`exec_bg` process writes is a separate switch: with `fs.exec_confinement: landlock`, a scoped exec may write only under `root`, `grants`, the root's git dir and `fs.exec_writable`, in either mode. Reads stay open, and setuid binaries do not work in a confined exec. Without Landlock the exec fails closed with `S222`. Unscoped execs (the console terminal, other workers) and sandbox targets are never confined.

### The session follows a worktree it creates

When a session's host `shell::exec` runs `git worktree add`, git registers a new worktree, and that directory's name appears on the command line, the session moves there: `shell::turns::on-post-call` answers the harness with `mutations.fs_scope.root`, and the rest of the turn and later turns run in the new worktree (in the same subdirectory when the root was one and it exists there). The proof is git's worktree list before and after the call, not the exit code or argv parsing, so `-C`, `sh -c` and relative paths work; a directory named only through a shell variable or a script, or whose name has whitespace, does not move the session.

- Run the `git worktree add` as the only call of its step. Use relative paths in the new worktree only after the session-context note confirms the move; calls already written in the same step are re-anchored to it.
- Under `workspace` the old checkout leaves the session's scope and the new worktree needs no grant. With `fs.exec_confinement: landlock` the worktree must be where the exec could write (the root, a grant or `fs.exec_writable`); under `configured_roots` it must be inside `fs.host_roots`. A denylisted directory is never adopted.
- `git worktree remove` of the worktree the session is rooted in returns it to the repository's main checkout, and `git worktree move` of it takes the session along; moving any other worktree does not move the session. With `fs.exec_confinement: landlock` that way back needs the worktree's parent and the main checkout writable for the exec (a grant or `fs.exec_writable`); otherwise the exec cannot delete its own root, so git empties the worktree, drops its registration and then fails, and the session stays in that empty directory.
- With `follow_worktree: false` on the call (a boolean, default `true`), the session stays in its folder: a worktree that call adds does not move it. The session's own worktree behaves as above: moved, it takes the session along; removed, the session returns to the main checkout, even when the same call adds another worktree (unless that one is at or under the removed folder).
- For a worktree meant for a child or a side look, pass `follow_worktree: false` or use `worktree::create`; neither moves the caller.

## Quick start

```sh
npm install iii-sdk
```

```ts
import { registerWorker } from 'iii-sdk'

const iii = registerWorker(process.env.III_URL ?? 'ws://127.0.0.1:49134')

const result = await iii.call({
  function_id: 'shell::exec',
  payload: { command: 'echo', args: ['hello'] },
})

console.log(result)
```

A script like this started through `shell::exec` or `shell::exec_bg` does not see the worker's `III_URL`, so it falls back to `ws://127.0.0.1:49134`: pass `III_URL` in that call's `env` (or list it in `env.allow`) to point it at an engine.

The example runs on the host. The same payload retargets at a microVM with `target: { kind: 'sandbox', sandbox_id: '<uuid>' }`. The other entry points are `shell::exec_bg`, `shell::status`, `shell::kill`, `shell::list`, `shell::config-status`, plus the `shell::fs::*` family (`ls`, `stat`, `read`, `write`, `grep`, `sed`, `mkdir`, `rm`, `chmod`, `mv`).

## Functions

| Function | Purpose |
|---|---|
| `shell::exec` | Run a command in the foreground; returns stdout, stderr, exit code, and timing. Blocks until exit or timeout; on the host target a process the command leaves in the background is not waited for (`output_open: true`): each stream is read until a second of silence after the command exits, or until the timeout if that process keeps writing. Start one that must stay up with `shell::exec_bg`. Accepts optional host-only `cwd` (confined to `fs.host_roots` when set, else absolute), `env` (deny-only, gated by a dangerous-key denylist), and `stdin` (string piped to the program's stdin, then EOF) — see [Per-call `cwd`, `env`, and `stdin`](#per-call-cwd-env-and-stdin-host-target). `secret_env` gives the program a secret the caller isn't given — see [A secret for a command](#a-secret-for-a-command-secret_env-host-target). `follow_worktree: false` keeps the session in its folder when the command adds a git worktree — see [The session follows a worktree it creates](#the-session-follows-a-worktree-it-creates). |
| `shell::exec_bg` | Spawn a command as a background job; returns `{ job_id, argv }` immediately. Accepts an optional caller-chosen `job_id` on host and sandbox targets so you can [observe its completion before starting the job](#background-job-completion-shellon-job-finished). Host-targeted jobs run until they exit or `shell::kill` terminates them — unbounded by default, and capped only when the operator sets a positive `max_bg_timeout_ms` (default `0` = unbounded), after which a runaway job is killed and its status becomes `killed`. Sandbox jobs honor `timeout_ms`. Same optional host-only `cwd`/`env`/`secret_env`/`stdin` as `shell::exec`. Host commands run in their own session, without a terminal: one that needs it (a password or host-key prompt) fails, and a job that stays stopped for 30 seconds is killed with the reason in its stderr. A job that still runs when the worker ends is killed with it, [also after a crash](#background-jobs-and-the-worker). |
| `shell::status` | Fetch one job's full record: state, exit code, and captured stdout/stderr. A running host job shows the last 8 KiB of each stream, flagged truncated when there is more, and the first `max_output_bytes` once it ends (a stream that a grandchild holds open past the job's end keeps the last 8 KiB). A missing id — one that never existed, aged out past `job_retention_secs`, or was lost when the worker restarted (job records live only in its memory) — returns an `S211` ("no such job") error that says so. |
| `shell::list` | Enumerate current jobs as lightweight summaries; argv, stdout, and stderr are redacted. |
| `shell::kill` | Terminate a running background job by `job_id`. Sandbox jobs cannot be hard-killed: the record flips to `killed` but the in-VM process runs until its `timeout_ms` (or `sandbox::stop`). |
| `shell::kill-session-jobs` | *(harness-internal — not agent-callable)* Kill every running background job owned by the given `session_ids`; returns `{ killed }`. The harness stamps the calling session on each agent's `shell::exec_bg`, and `harness::stop` calls this for the stopped session tree. Jobs started outside a harness session have no owner and never match. |
| `shell::stop-job` | *(harness-internal — not agent-callable)* A person's Stop on one background job, by `job_id`: as `shell::kill`, and the job then says `stopped_by: "person"`. |
| `shell::list-session-jobs` | *(harness-internal — not agent-callable)* The running background jobs owned by the given `session_ids`: `{ jobs: [{ job_id, session_id, program, started_at_ms, group? }] }`. `program` is a name, never the command line, which can hold a password. `group` names its process group as `shell::servers::list` does. |
| `shell::servers::list` | The programs that listen on a port and were started from a chat; `{ all: true }` adds the others. Read only. See [Running servers](#running-servers-shellservers). |
| `shell::servers::stop` | *(the person's click, not agent-callable)* Stop one server by its `id`: `{ id, asked? }` → `{ state: "stopped" \| "gone" }`. See [Running servers](#running-servers-shellservers). |
| `shell::servers::stop-own` | An agent's stop, for a server that was started in its own chat: `{ id }` → `{ state: "stopped" \| "gone" }`. See [Running servers](#running-servers-shellservers). |
| `shell::config-status` | *(operator/automation only — not agent-callable)* Report the last hot-reload outcome: `last_outcome` (`applied`/`rejected`), `last_error`, and `rejected_reloads` (count since boot). A rejected outcome or non-zero count means a stored config was refused and shell is enforcing an older policy than the central store. Takes no arguments. |
| `shell::fs::ls` | List a directory's entries with structured metadata, sorted by name and paginated: `page` (1-based, default 1), `page_size` (default 500, max 2000); the response carries `total`, `page`, `page_size`, `has_more`. |
| `shell::fs::stat` | Read one path's metadata (size, mode, symlink flag). |
| `shell::fs::mkdir` | Create a directory, optionally with missing parents. Returns `{ created, path, already_existed }`. |
| `shell::fs::rm` | Remove a file or directory, optionally recursive. Returns `{ removed, path, was_present }`. |
| `shell::fs::chmod` | Change a path's mode, and optionally its uid/gid. Returns `{ entries_changed, path, recursive }`. (**Breaking**: field renamed from `updated` to `entries_changed`.) |
| `shell::fs::mv` | Rename or move one path within the jail. Returns `{ moved, src, dst, overwrote }`. |
| `shell::fs::grep` | Recursive regex search across a tree; returns structured matches. Keys are singular `include_glob`/`exclude_glob`; the case flag is `ignore_case`. |
| `shell::fs::sed` | Regex find-and-replace across one file or many. |
| `shell::fs::write` | Write a file. Simplest form passes inline string `content` (host target only): `{ path, content: "file text" }`, with `mode` (octal, default `"0644"`) and `parents: true` to create parents. A `ContentRef` object in `content` instead streams large/staged payloads through an SDK channel (temp file + atomic rename) and is **required** for sandbox targets — an inline string on a sandbox target returns `S210`. Batch form: pass `files: [{ path, content, mode?, parents? }, ...]` (host, inline per file) to write several files in one call; the response then carries per-file `files: [{ path, bytes_written }]`. A single-file write leaves `files` empty and returns `{ bytes_written, path }`. Supplying both single `path`/`content` and `files` returns `S210`. |
| `shell::fs::read` | Stream a file's bytes out through an SDK channel. For an inline read on the web surface, use the `harness::fs::read_inline` wrapper instead. |
| `shell::scm::commit-message-config` | *(console only)* The live `commit_messages` settings: `{}` → `{ model: string \| null, thinking, instructions }`. See [Commit messages](#commit-messages-shellscm). |
| `shell::scm::commit-message` | *(console only)* Write a git commit message for a diff, through `writing::draft` unless a model is set: `{ changes, recent_subjects?, scope?, fallback_model?, previous?, change? }` → `{ message, model }`. See [Commit messages](#commit-messages-shellscm). |
| `shell::scm::branch-name`, `shell::scm::stash-message` | *(console only)* Write that text through `writing::draft`: `{ text, scope?, previous?, change? }` → `{ text, model }`. See [Other texts](#other-texts). |
| `shell::scm::repository` | *(console only)* The repository of a folder: `{ path }` → `{ repository: "owner/name" \| null, host: "github.com" \| null }`, from its git remote `origin`; both or neither. The remote's address stays in the worker, because it can hold a password. `GIT_FAILED` when git couldn't be asked. |
| `shell::worktree::create` | *(console only)* Make a git worktree of a repository, from the newest commit of the remote: see [Worktrees](#worktrees-shellworktree). |
| `shell::worktree::list` | *(console only)* The worktrees `create` made in a repository: `{ path }` → `{ worktrees: [{ path, branch?, last_used_at, folder_gone? }] }`. See [Disk space](#disk-space-of-worktrees). |
| `shell::worktree::usage` | *(console only)* What removing one of them would free: `{ path }` → `{ frees_bytes, linked_bytes, at_most, complete }`. See [Disk space](#disk-space-of-worktrees). |
| `shell::worktree::remove` | *(console only)* Remove one worktree `create` made, with its branch, if nothing gets lost: `{ path, dry_run? }` → `{ path, branch? }`. See [Removing worktrees](#removing-worktrees). |
| `shell::worktree::sweep` | *(console only)* The same for every such worktree of a repository that nobody used for a while: `{ path, in_use, unused_days, dry_run? }` → `{ removed: [{ path, branch? }], kept: [{ path, why }] }`. See [Removing worktrees](#removing-worktrees). |
| `shell::repository::clone` | *(internal)* Clone a repository in the background: `{ url, path, key?, older_files_later? }` → `{ clone, created }` at once. See [Cloning](#cloning-a-repository-shellrepository). |
| `shell::repository::create` | *(internal)* Make a new repository from a name: `{ name, parent, key? }` → `{ path, branch, commit?, commit_failure? }`. See [A new repository](#a-new-repository-shellrepositorycreate). |
| `shell::repository::clone-with-account` | *(internal)* The same with the login of the `github` worker, which git does not get to know: also `{ account: "github", repository_id? }`. See [Cloning with an account](#cloning-with-an-account). |
| `shell::repository::status` | *(internal)* How clones stand: `{ id? }` → `{ clones }`, the newest first. |
| `shell::repository::stop` | *(internal)* End a clone and delete what it fetched: `{ id }` → its status. |
| `shell::repository::retry` | *(internal)* Start a clone again that failed, was stopped or interrupted: `{ id }` → its status. |
| `shell::repository::forget` | *(internal)* Take a clone that ended off the list: `{ id }` → `{ forgotten }`. |
| `shell::worktree::setup::get`, `::cancel` | *(console only)* How far a `shell::worktree::create` with a `setup` id is, and stopping it: see [Worktrees](#worktrees-shellworktree). |
| `shell::worktree::restore` | *(console only)* Make a worktree again whose folder is gone, on its branch: `{ path, dry_run? }` → the answer of `create`. See [Bringing one back](#bringing-one-back). |

Every `shell::fs::*` call accepts the same optional `target` as `exec`, so host and sandbox share one wire shape.

## Code surface (`coder::*`)

The shell worker also serves the **`coder::*`** code-file functions (the former
standalone `coder` worker, folded in). They are agent-ergonomic, structured
file operations that share `shell::fs::*`'s jail (`fs.host_roots`). When it's
empty (the shipped default — see [Zero-config default](#zero-config-default)),
both surfaces are unjailed and `coder::*` keeps the engine workspace cwd +
`/tmp` only as relative-path anchors.

| Function | Purpose |
|---|---|
| `coder::info` | Discover the jail: roots, caps, response budgets, exclude/non-accessible globs. Call first. |
| `coder::read-file` | Windowed reads (`line_from`/`line_to`), `stat` probe, byte-budgeted full reads, and multi-file batch reads. |
| `coder::search` | Literal/regex content + path search over a folder or one file, with context lines, bounded by match/byte budgets. `respect_gitignore: true` skips what `.gitignore` hides; `fuzzy_paths: true` ranks path matches quick-open style, best first. |
| `coder::list-folder` | Paginated single-folder listing. |
| `coder::tree` | Recursive depth- and per-folder-bounded directory snapshot. |
| `coder::create-file` / `coder::update-file` / `coder::delete-file` / `coder::move` | Batched create, line/regex edits, delete, and atomic rename/move. After create or update writes a `worker-compose.yaml`, the worker asks `compose::validate` about it, and that file's result carries a `notice` when the validator refuses the file's format (codes `INVALID_COMPOSE_FILE`, `UNSUPPORTED_WORKER_SOURCE` and `RESERVED_ENV_OVERRIDE`). The write stands. Each entry is checked after the whole call has written, so two entries that name one file are both judged on what the file holds then. A file with a `$` or a `\` in it, or over `max_read_bytes`, is not checked, and on Windows no file is; a file that mentions `env_file` gets no notice for a reserved name. |
| `coder::list-templates` | The worker templates `coder::scaffold-worker` creates from, with their language and the compose containers they need. Read from `code.templates`: a local `dir`, or a cached shallow clone of `url` at `ref` (`refresh: true` re-fetches it). |
| `coder::scaffold-worker` | Create a worker from a template in a missing or empty folder whose last segment is the worker name (default `workers/<name>`), all or nothing, with the template's name token replaced in paths and text, and return `compose_add`, the `compose::add` payload to send whole, adding `start_after` to its entry and missing `requires` as more entries (`{ workers: [compose] }`; the bare `worker` string form drops the scripts). Writes go through the `coder::create-file` path and show in the turn summary. |

Roots come from `fs.host_roots` (with the cwd+`/tmp` fallback noted above);
protection globs come from `code.non_accessible_globs` in the shipped
`config.yaml`'s `code:` block — the **same** list `shell::fs::*` enforces.
`coder::*` returns its own `C2xx` codes. Since 0.10.0, shared `C2xx` and
`S2xx` numbers mean the same failure class; coder-only failures are called
out explicitly below:

| Code | Meaning | fs twin |
|---|---|---|
| `C210` | Malformed input: bad payload, illegal line numbers, overlapping ops. | `S210` |
| `C211` | Path not found, permission denied, matched `non_accessible_globs`, or under `fs.denylist_paths` — deliberately ONE code and wording for all four, so a caller can't probe for a denied path's existence. The wording names `coder::info`'s `non_accessible_globs`, so an agent can check a path against them and tell the person it is protected. | `S211` |
| `C213` | `create-file`/`move` saw an existing target and `overwrite=false`. | `S213` |
| `C215` | Path escapes every allowed root, lexically or through a symlink (jailed mode only). | `S215` |
| `C216` | Underlying I/O error. | `S216` |
| `C218` | File exceeds `max_read_bytes`/`max_write_bytes`. | `S218` |
| `C220` | Path resolves inside a configured root but outside the per-call `scope_root` the session is scoped to. | `S220` |
| `C221` | Optimistic whole-file save conflict: the file no longer matches `expected_revision`; no bytes were written. | n/a |
| `C230` | Worker templates unavailable: `code.templates.dir` holds no template manifest, or the templates repo cannot be cloned and no cached copy exists. | n/a |
| `C231` | `coder::scaffold-worker` named a template that does not exist or has no `worker:` block. | n/a |
| `C232` | Worker name breaks `^[a-z][a-z0-9]*(-[a-z0-9]+)*$` (1–63 characters), or the scaffold `directory` does not end with the worker name. | n/a |
| `C233` | Scaffold target directory exists and is not empty; nothing was written. | n/a |
| `C234` | Invalid template: a bad `template.yaml` or `worker:` block, a `files:` entry that is absolute, contains `..`, is missing or leaves `worker.dir` through a symlink, a worker file that is not UTF-8 text (binary files are not supported), or no `containers.<worker.compose>` in its `worker-compose.yaml`. Nothing was written. | n/a |
| `C235` | `coder::scaffold-worker` with `start` (the default) found a container named after the worker already in the stack: adding it would repoint that container at the new folder. Checked before any write, so nothing was written; pick another name, or pass `start: false`. | n/a |

No separate install: `iii call compose::add worker=ide` brings the whole surface.

## Terminal sessions (`shell::pty::*`)

The console's terminal runs on this worker: `shell::pty::open` starts a
persistent host PTY, `write` sends base64 keystrokes, `resize` follows the
pane, `attach`/`detach` survive a reload (buffered output replays from a
sequence number, out of a 2 MiB ring buffer), and `close` terminates the
session. These are console plumbing — flagged `internal` and `trace_hidden`,
so their spans stay out of the default trace view; one span per keystroke
buries the work worth reading.

A session runs the user's login shell by default, or the program a caller
names:

| Field on `open` | Meaning |
|---|---|
| `program` | Program to run instead of the login shell, resolved on PATH. A caller that can open a login shell can already run any program by typing it, so this is reach, not privilege — it is what lets a session BE one program, with no shell around it. |
| `args` | argv for `program`; ignored without it. |
| `conversation_id` | The chat the terminal is opened from, by its iii session id. A console page passes its own chat; an agent that calls from a shell (`iii call`, as Claude Code and Codex do) passes `$III_SESSION_ID`. A call the harness makes for a chat (its turn, an agent's observer) carries that chat by itself, and it wins ([`crates/calling-chat`](../crates/calling-chat/src/lib.rs)). Without either the terminal belongs to no chat. Not `session_id`, which is a terminal here. See [below](#terminals-of-a-chat-conversation_id). |
| `env` | Extra environment for the session. Deny-only: an exec-hijacking key (`PATH`, `LD_*`, `DYLD_*`, `BASH_ENV`, ...) refuses the whole call, and so does a key that is not a variable name (`[A-Za-z_][A-Za-z0-9_]*`) — a key like `PATH=/tmp/evil` would otherwise carry its own assignment past the `PATH` rule. |

`cwd` resolves through the same jail as `shell::fs::*`, so what it can reach is
whatever that config says:

- `fs.host_roots` set: a session can only start inside a configured root.
- `fs.allow_unjailed: true` with `fs.host_roots` empty (**the shipped
  default**): there is no root to be inside, and `cwd` reaches the real
  filesystem, held back only by `fs.denylist_paths`.

Either way this bounds where a session STARTS. A login shell can then `cd`
anywhere its user can, which is the point of a terminal.

Output goes to a browser-registered console handler and nowhere else:
`iii::<worker>-ui::pty-output::console-<browser-id>`. The `<worker>-ui`
segment is not pinned to this worker's own page — a worker that runs its own
program in a session serves its own console page, and therefore its own
handler — but the shape is enforced, so a session can never be pointed at an
arbitrary function on the bus. Now and then the worker waits for the handler's
answer, so that a program doesn't run ahead of a slow line: a handler that
answers late slows its program down.

Each pane carries a font-size stepper (8–40 px, 14 by default; Ctrl or ⌘ +
scroll does the same). The size is a browser preference rather than a worker
setting — the same person reading the same engine from a laptop and from a
wall display wants two different answers — so it is stored per browser and
read by every terminal the console renders, this worker's panes and the
agent-CLI pages alike. A change refits the pane, which resizes the PTY
through the ordinary `shell::pty::resize` path.

### Taking a session back (`shell::pty::adopt`)

The reconnect token is what proves a caller opened a session, and a browser
that loses its storage loses the token while the program keeps running — an
agent still working in a workspace nobody can reach. `shell::pty::adopt` is
the way back, under two rules that keep it from being a way in:

- **The session must be unattached.** A terminal someone is watching is never
  taken from them; only one nobody holds.
- **The new output handler must name the same console page as the old one.**
  The browser id may differ — that is the point — but `iii::claude-ui::…`
  cannot adopt a session whose output went to `iii::pi-ui::…`.

An adoption whose answer got lost is answered again to the same caller for the
same `request_id`. Credentials rotate on adoption, so whatever the previous owner still held
stops working, and an in-flight retry of the old attach cannot resurrect it.
`shell::pty::sessions` is how a page finds its orphan: every session reports
`ui`, the console page it belongs to (a page, never a browser), whether or not
anyone is attached.

`shell::pty::sessions` lists live sessions with their program, cwd, status,
last sequence number, replayable frames and bytes, current output target, the
chat they were opened from (`conversation_id`), when (`opened_at_ms`), and
whether the program has ended (`exited`).
No credentials: it exists to separate a terminal that shows nothing because
no output arrived from one whose frames the browser dropped.

## Running servers (`shell::servers::*`)

`shell::servers::list` says which programs on this machine listen on a port and
which chat they were started from, so that a chat can show its dev servers.
`shell::servers::on-changed` ([below](#observable-functions)) brings the same
answer when it changes, but for no observer a server's `session_id` or `job_id`:
an agent may observe too, and who may know the chats asks
`shell::servers::list` when the event comes. `{ servers, supported, read_at_ms,
localhost? }`, sorted by port:

| Field of a server | Meaning |
|---|---|
| `id` | Names this program and this port, to stop it. A later program with the same process number has another one. |
| `port`, `host` | Where it listens. `host` is the widest of its addresses: `0.0.0.0` or `::` is the whole network. A program on IPv4 and IPv6 is one server, on two ports it is two, and two programs on one port are two. Helpers in its process group that got the port from it (gunicorn's workers) are part of it. A helper in a group of its own is a server of its own, since a stop of the first one doesn't reach it; Linux tells only one holder of a shared socket, so there it is listed once the first one has let go of it. |
| `url` | `http://localhost:<port>`, a guess. The worker sends no request to any port: a stray one has broken programs that were no web servers. |
| `name` | The program, or the script behind an interpreter (`vite`, not `node`). Never an argument and never the command line, which can hold a password. Absent when the system tells only that the port is taken. |
| `folder`, `started_at_ms` | Its working folder, and when it started. |
| `session_id` | The chat it was started from; a sub-agent's own. Absent when it was started from none (only with `{ all: true }`), for other chats' when a call comes from a chat, and always in the event. |
| `from` | `agent`, `terminal` or `script` (a page started it for a person, such as a project's script; `job_id` names it, and once that job has ended, what it left running says `agent`). A terminal of this worker doesn't know its chat yet, so what a person starts in one is only in `{ all: true }`. |
| `job_id` | The background job it runs in, for `shell::status`. Absent wherever the chat is withheld. |
| `group` | Names its process group, to compare with another worker's list of commands that has the same key (`iii_processes::group_key`). Absent when the group's first process has ended. |
| `can_stop`, `why_not` | `false` when a signal to its process group would also reach a part of iii, an agent or a terminal's shell, or when the system doesn't let the worker look into it, with the reason in words. An agent is known when iii started it. Of those somebody starts by hand, Claude Code, Codex, OpenCode and Gemini CLI are known by their program's name; any other is a program like the rest, and ends with a server in its group. |
| `also_ends` | The ports of the other servers in its process group, which end with it, sorted. Counted are all that could be listed, whichever chat they belong to and also without `{ all: true }`. Left out when there are none. |
| `ask_first` | It, or one that ends with it, was started from no chat, or its process group has a program of another chat, whether that one listens or not: stop it only after a question to the person that names the program and its folder. |

**Whose it is** it says itself: a command of this worker has
[`III_STARTED_FROM_SESSION`](#per-call-cwd-env-and-stdin-host-target), an ACP
agent and Claude Code's shells `III_SESSION_ID`, and whatever they start
inherits it, also when the command that started it has ended. Any program can
write any chat into it, but only for itself and for what it starts. Not listed, `all` or not: the
engine, compose and workers, an agent's own process with its helper programs,
and the port a browser is driven through.

**A program the worker can't look into** has a port and an address on Linux and
nothing else, not even a `name`, and can't be stopped here. That is another
user's program, one of its own user that hides itself (`sshd` with a forwarded
port), and in a container also another user's for a worker that runs as root,
unless it has `CAP_SYS_PTRACE`. While somebody observes, the worker looks once a
minute whether it can by now. macOS doesn't tell of other users' ports at all.

**How new it is.** Calls of `shell::servers::list` within a second share one
reading, and `read_at_ms` says when that was. A stop always reads anew.

**Which `localhost`.** The ports are on the one of the `ide` worker. `localhost`
in the answer names it: a worker that shares it has the same
`iii_processes::localhost_key()`, one on another machine or in a container with
a network of its own has another. Without it that is not known.

**Stopping** asks the server's process group to end (SIGTERM) and ends what
still runs after 3 seconds, also one that a server started in its place when it
was asked. The answer is `stopped` once the group is empty. That doesn't say the
port is free: a helper in a group of its own can still hold it, and is then a
server of its own in the next reading. Everything is read again first, so an `id`
of a program that has ended does nothing: `gone`, no error. Two servers that one
command started in one group end together (`also_ends`). There are two functions,
so that what a caller may do never depends on its arguments:

- `shell::servers::stop` is the person's click and reaches every server that
  can be stopped. The harness refuses it to agents, code-runner to scripts, and
  the worker refuses a call that comes from a chat (`not_for_agents`). Without
  `asked: true`, one with `ask_first` is refused with `ask_first`. The worker
  can't prove that a person clicked: a call that doesn't come from a chat counts as
  the person's, also when a program makes it, and `asked` is its word. On the
  machine itself that gives nothing new, since a program that runs there as the same
  user can end these processes without iii.
- `shell::servers::stop-own` is an agent's and reaches what was started in its
  own chat, anything else is `not_this_chat`, also when only a program that ends
  with it names another chat or none. That counts every process in its group,
  not only those that listen. One whose environment can't be read, often
  another user's, counts as the chat's when a program that still runs, in the group
  or at the start of its session, was started by this worker for the chat: nobody
  gets into a session who wasn't started in it. Otherwise it is `not_this_chat`
  too. The chat comes from the harness, in
  the call's metadata, and only on the calls of its own turns. It counts only
  when the harness itself makes the call: the worker asks the engine
  (`engine::workers::info`) whether the calling connection is the one that
  registered `harness::send` in this worker's namespace. A call by another
  harness's agent, a script, a shell or an observer is refused with `no_chat`,
  whatever its metadata says, and so is every call on an engine that doesn't say
  who calls. When the engine doesn't answer the question, it is
  `caller_unknown`, and nothing is stopped. A listener with a list of exposed
  functions has to expose `engine::workers::info` to this worker for that. A
  sub-agent's servers are not its parent's.

Both refuse a server with `can_stop: false` as `cannot_stop`. A background job
stopped with `shell::servers::stop` ends as `killed` with `stopped_by: "person"` in
its record and its event, so that its agent doesn't take it for a crash. It names
the person's control, and is no proof of who used it. One that had
already ended by itself says nothing of the sort.

Linux and macOS. Where ports can't be read, `supported` is `false` and the list
is empty.
### Terminals of a chat (`conversation_id`)

A terminal remembers the chat it was opened from, and
`shell::pty::sessions { conversation_id }` lists one chat's. Close the IDE
pane and its terminals keep running. When the terminal dock of that chat opens
again with no terminals of its own, in any pane or browser, those no pane shows
come back with their output instead of a new shell starting; one whose program
has ended comes back too, with its last output and its exit. One that is on
screen in another pane or another browser stays there. Two windows of the same
browser are the exception: they share what the pane remembers, so the second
one takes the terminal over from the first. A terminal keeps its chat when the
pane moves to another chat, and closing it by hand still ends it.

Closing the window lets go of its terminals at once. When a browser crashes or
drops off the network, the worker lets go a minute after the engine sees its
connection end, if nothing serves that page's output by then. A machine that
vanishes without closing its connection can take the network much longer to
notice. This is for the IDE page's terminals: another worker's page, such as
Claude Code's, may not attach again after a drop, so its terminals stay
attached.

The chat decides what is shown, never what is allowed: any caller can write
any chat id, so `attach`, `adopt`, `write` and `close` do not look at it. A
call to `shell::pty::sessions` that comes from a chat gets every row, but no
other chat's `conversation_id`. A sub-agent's own id is kept as it is, not
turned into the chat it works for: only the console page opens these terminals,
and it names the chat on screen.

The worker keeps at most 16 terminals, over all chats, ended ones included.
When a new one finds no place, the oldest ended one that no pane shows gives up
its own, unless a program it left behind still runs in the shell's process group
or in the foreground one. A background job of an interactive shell has a group
of its own: its terminal can be cleared, and the job runs on. With none to
clear, the refusal says how many there are in this chat, in other chats and
outside any chat.

## Commit messages (`shell::scm::*`)

The Commit panel's **Generate** button writes a commit message for the ticked
changes. By default the [`writing`](https://github.com/iii-hq/workers/blob/main/writing/README.md)
worker writes it: one small model, in the style you set there. The page runs git
and prepares the diff text, and this worker brings the rules for a commit
message. Both functions are console-only (`internal: true`, denied to agents in
`iii-permissions.yaml`: a call spends model budget outside the harness loop's
accounting). Every way needs a provider on `llm-router`.

Who writes:

1. The model in `commit_messages.model`, when you set one.
2. `writing::draft`, with its own model, thinking and style.
3. The chat's model (`fallback_model`), when no `writing` worker runs. `writing`
   is not a dependency of this worker.

After a message was written, **Shorter** and **Try again** under the field change
it, and **Undo** steps back through the versions to what you had typed. When you
edit a written message it is yours: the versions between are gone, and **Restore
draft** swaps it with what you had typed before.

| Function | Request | Response |
|---|---|---|
| `shell::scm::commit-message-config` | `{}` | `{ "model": string \| null, "thinking": string, "instructions": string }` from the live config (`model` trimmed, blank → `null`). |
| `shell::scm::commit-message` | `{ "changes": string, "recent_subjects"?: string[], "scope"?: string[], "fallback_model"?: string \| null, "previous"?: string, "change"?: "shorter" \| "again" }` | `{ "message": string, "model": string }`, `model` being the one that wrote it. |

- **Protected files**: of a file `code.non_accessible_globs` protects, the page
  sends the name and not the content.
- **Change a message**: `previous` is the message, `change` says how: `shorter`,
  or `again` for another version. Without `previous`, `change` is ignored.
- **Settings of a project or repository**: `scope` goes to `writing` as it is. The
  page sends `["project:<id>", "repo:<owner>/<name>"]`: the chat project whose
  folder holds the checkout (for a worktree, the main checkout) and the
  repository of the remote `origin`. Without a harness, a project or such a remote
  that part is left out. When it can't be read, Generate stops and says why: the
  setting it would miss can name another model. The other ways to write don't
  know a scope, so with `commit_messages.model` set it goes on without one.
- **Protected files**: of a file `code.non_accessible_globs` protects, the page
  sends the name and not the content.
- **Rules**: an imperative summary of at most 72 characters, an optional
  72-column body, in the style of `recent_subjects`. They are the kind `commit` of
  `writing`, so its settings for that kind count too.
  `commit_messages.instructions` win over all of these.
- **Your own model, or the chat's**: asked through `router::complete` (120 s
  timeout, at most 1024 output tokens). `provider::model` is split on the first
  `::` into the router's `provider` and `model`; a bare id sends only `model`.
  `commit_messages.thinking` is one of the model's levels, sent in its own word to the model's provider, and as `thinking_level` where the router has a word for it; `default` sends neither.
- **A long diff**: 60000 characters are read, and the page sends no more: it keeps
  the start and marks the cut with `[diff truncated]`. Of a longer `changes` from
  another caller, `writing` keeps the start and the end, the other ways the start.

### Other texts

**Generate** also writes, with the same Shorter, Try again and Undo, where there is
something to write from:

- a stash's message, from the changes set aside;
- the name of a new branch, from the uncommitted changes it takes along, the
  commit it starts at or the stash it unpacks;
- a new name for a branch, from the subjects of its own commits.

Only `writing` writes these. Of a protected file (`code.non_accessible_globs`)
the page sends the name and never the content here too.

| Function | Kind | What `text` holds | What comes back |
|---|---|---|---|
| `shell::scm::branch-name` | `branch` | What the branch is for, and recent branch names | A name git takes, at most 64 characters. It may be in use already |
| `shell::scm::stash-message` | `stash` | The changes set aside | One line |

Both take `{ "text": string, "scope"?: string[], "previous"?: string, "change"?: "shorter" \| "again" }`
and answer `{ "text": string, "model": string }`. They are console-only too.

Errors carry `{ code, message }`:

| Code | Meaning |
|---|---|
| `NO_MODEL` | Nothing can write now: `writing` found no model that answers, or it doesn't run and no model was set or passed. |
| `EMPTY_CHANGES` | `changes` is empty or whitespace. |
| `LEVEL_NEEDS_PROVIDER` | `commit_messages.thinking` is a level only the model's provider knows (such as `max`), and the model is a bare id: write it as `provider::model`. |
| `EMPTY_TEXT` | `text` is empty or whitespace. |
| `NO_WRITER` | No `writing` worker runs, and only it writes this kind. |
| `ROUTER_FAILED` | The call failed. For `router::complete` (provider not configured, `llm-router` not installed, timeout, or a turn that ended in an error) the message names the router's reason; for `writing` only a code, never your text. |
| `EMPTY_MESSAGE` | The model answered with no usable text. |

## Worktrees (`shell::worktree::*`)

`shell::worktree::create` makes a git worktree of the repository a folder is in, as `<repo>.<branch>` beside its main checkout. It is a console function: an agent runs `git worktree add` itself, and [its session follows](#the-session-follows-a-worktree-it-creates).

| Field | Meaning |
|-------|---------|
| `path` | Any folder in the repository, or in one of its worktrees. |
| `branch` | An existing branch is checked out; a new name becomes a new branch. Left out: a new `chat-<id>`. |
| `base` | Where a new branch starts: a branch, tag or commit. Left out: the default branch. Refused for a branch that exists and has no worktree yet; one that has a worktree is given back as it is, and `base` is not looked at. |
| `from_remote` | Default `true`: fetch the base branch and start from the remote's newest commit. Without that branch on a remote, the local one counts. The new branch has no upstream then: it is one of its own, and a plain `git push` must not aim at the base. `false` starts from what is here. |
| `setup` | An id of the caller's choice, new for every worktree, to follow the call by: see below. |

**Fast checkout.** The worker keeps up to three checkouts per repository under `data/shell/worktree-checkouts`, and the files of a new worktree share their disk space with one of them until they change. That works on APFS (macOS), and on Btrfs or XFS with reflinks (Linux), on the same volume and with git 2.42 or newer. Any other disk, a sparse checkout, Git LFS and other filters get an ordinary checkout. `worktrees.fast_checkout: false` turns it off.

It answers `{ path, folder, branch, created, base?, commit?, note?, disk? }`. `folder` is the subfolder `path` named, inside the worktree, or the worktree itself when it has no such subfolder or that one is denied. `created: false` means the branch already had this worktree. `note` is one sentence for the person: why it does not start from the remote's newest commit (the fetch failed, the remote has no such branch, no default branch is known here), that local commits were left out, that the space a worktree takes or the disk has free is not known, or that the `post-checkout` hook failed. A refused or failed call leaves no folder and no branch behind, with two exceptions, and the error (`S216`) names the folder then: when a `post-checkout` hook fails and has made the repository's git settings unreadable, and when git ran out of time and nobody can tell that the folder is its own. The new folder, the one named by `path` and the main checkout must be inside `fs.host_roots` when those are set, and none of them in `fs.denylist_paths`. `denylist_patterns` is not asked: it is for the commands a caller writes, and here git gets fixed ones. Git and the repository's hooks run with the environment `shell::exec` gives a command (`env.inherit`, `env.allow`).

**Following it.** A fetch and a checkout can take minutes. With a `setup` id, a page shows how far the call is and can stop it. `shell::worktree::setup::get { id }` answers `{ setup }`, also after a reload; `shell::worktree::setup::on-changed` is called with the same object while it moves on, at most every ~100 ms (filter on `input.id`):

`{ id, revision, phase, started_at_ms, ended_at_ms?, branch?, base?, path?, steps, error?, answer? }`

`phase` is `running`, `done`, `failed` or `cancelled`, and `revision` goes up with every change. A `done` one has what the call answered as `answer`, for a page that was reloaded in between. Each step is `{ id, label, status, started_at_ms?, ended_at_ms?, percent?, detail? }`: `fetch` and `checkout` today. Show whatever steps there are by their `label`. `status` is `pending`, `running`, `done`, `skipped`, `warning` (done, but not as asked for, such as an unreachable remote) or `failed`. `percent` is git's own, of the files it writes, and gone while a hook runs after them.

`shell::worktree::setup::cancel { id }` stops it and answers `{ cancelled, setup }` once the folder and the branch the call made are gone (a base branch it has fetched stays fetched); the call itself fails with `S225`. When the folder can't be removed, it answers `cancelled: false`, and the setup and the call (`S226`) name what is left. A branch that existed before stays. One that had ended already stays as it is, with `cancelled: false`. An id that is still running is refused for a second worktree. Setups are kept in memory, the last 50 after their end.

### Disk space of worktrees

On most Linux disks (ext4) every worktree takes its full size. Before `create` fetches or writes anything it works out what the new one will take: the files of the checkout `path` is in, by the sizes in git's index, each rounded up to 4 KiB. When a kept checkout can share its files (see Fast checkout), that is nothing; the first worktree of a repository always takes its full size, and when a fast checkout does not work out after all, it is asked again whether there is room for an ordinary one. In a bare repository it is not known: then it is not counted, and `note` says so. If less than `worktrees.keep_free_mb` (default 10240, `0` turns this off) would be left free on the disk, `create` refuses with `S227` and says what is needed, what is free and what has to stay free. A disk that does not say what is free is no reason to refuse; then `note` says that the limit was not looked at. A checkout is only kept for the next worktree when the disk has room for it by the same rule.

`create` answers with `disk: { bytes, shared }`: what the files of the new worktree take, and whether they share their space with another copy until they change (then `bytes` counts only the files in which it differs from the kept checkout, often 0). It is left out for a worktree that was there already, and when it is not known.

`shell::worktree::list` takes `path`, any folder in the repository, and gives the worktrees this worker's `create` made there (see the mark below): `{ worktrees: [{ path, branch?, last_used_at, folder_gone? }] }`. `last_used_at` is in milliseconds since 1970 and is what `sweep` goes by. It does not look at the worktrees' files.

`shell::worktree::usage` takes the folder of one of them and looks at every file in it, so ask for one at a time:

| Field | Meaning |
|-------|---------|
| `frees_bytes` | The disk space removing it would free. Blocks count, not lengths. |
| `linked_bytes` | The space of files that also have a name outside the worktree, as with pnpm's store. Not freed, and not in `frees_bytes`. |
| `at_most` | `true` on a disk that lets files share their space (APFS, Btrfs, XFS, ZFS, bcachefs): it does not say which do, so `frees_bytes` is a limit. Also on Windows, where files with a second name outside, as with pnpm's store, are not told apart. |
| `complete` | `false` when it took longer than 30 s or a folder could not be read; the numbers are then too low. |

It follows no links and does not leave the disk.

### Removing worktrees

`shell::worktree::create` leaves a mark, `iii-worktree.json`, in git's own folder for the worktree (`.git/worktrees/<id>`): the branch it was made for, the commit that branch started at, and whose it is, as a digest of this worker's data folder. Git deletes it with the worktree. The two functions below only touch a worktree with a mark of this very worker. One made by hand, by an older version, or by the worker of another engine on the same computer is never removed: this one cannot know who uses it.

`shell::worktree::remove` takes the worktree's own folder as `path` and removes it with its branch. It refuses with `S224` and says in one sentence what would be lost, and there is no `force`:

- uncommitted changes or untracked files, also changes git was told not to show (`assume-unchanged`, `skip-worktree`);
- ignored files that are nowhere else, such as `.env` or a local database. These go without a question, because nothing is lost with them: a folder `node_modules`, a folder with a valid [`CACHEDIR.TAG`](https://bford.info/cachedir/) in it (Cargo writes one into `target`), a symbolic link (not what it points to), and a file whose content is the same as that of the file at the same path in the main checkout. A file over 4 MiB is not compared, so it keeps the worktree;
- commits that neither a remote nor the default branch has. A squash-merged branch counts as merged once the default branch, here or as last fetched, has all its changes. Any remote's default branch counts for that, also one added since: the commits are in this repository then, on a branch that stays. It is no question to a remote. A file with a merge driver of its own is never merged for this look, and neither is a branch that shares more than one last commit with the default branch: then the commits count as only here. When the default branch does not have the commits, every remote the worktree was made with is asked once per call which branches it has now (`git ls-remote`). One that was added since, or that has another address by now, is not asked, and the answer names it. A remote branch known here, such as `origin/x`, only counts while the remote still has a branch at the very same commit: not when it was deleted there, or moved on since the last fetch. A remote that does not answer does not count, and the answer names it. Nothing is fetched or pruned, and no hook runs;
- a commit made while no branch was checked out and then left (`git switch` to a branch), if no branch and no remote has it: only the worktree's own log knows it. Amended and rebased commits do not count;
- a stash made on its branch. Stashes belong to the repository and would stay, but the branch they name would be gone. For a worktree on no branch: a stash made on a commit that no branch has;
- something that still runs in it: a background job this worker started there, or a terminal it opened there. On Linux and macOS also any other process of the same user that has its working folder in there; one that cannot be read does not count. Other systems do not tell this: there `sweep` keeps every worktree and says so, and `remove` does too, unless it is called with `nobody_there: true`;
- a lock (`git worktree lock`), or another git at work there;
- another worktree inside it, or one that has the same branch checked out (`git worktree add --force`);
- a submodule that is checked out in it, or was;
- an unfinished rebase, merge, cherry-pick, revert or bisect.

Build output in an ignored folder without a `CACHEDIR.TAG`, such as `dist`, keeps the worktree too: nobody can tell it from data.

**Right before it is deleted**, the folder gets another name beside its old one, `.iii-removing-<id>`, so that nothing new starts in it, and is looked at once more: changes, untracked and ignored files, another commit, running programs. If anything came up it gets its name back and stays. If it cannot be renamed, for example because a file in it is in use, it stays too. Meanwhile git's own lock is on the worktree, so `git worktree prune` does not forget it. The worker also notes the move in its own data folder (`data/shell/worktrees-aside`). Both take a little space, so every worktree keeps 16 KiB for that in git's own folder for it (`iii-reserve`), which a removal gives up when the disk is full. When the worker dies in between, its next start gives the folder its old name back, as does the next `sweep` or `create` in that repository or `remove` of this worktree. An empty folder that has the old name by then is replaced; anything else there is left alone, and the worktree waits until the name is free. A system lock on git's lock file tells a worker that is still at it from one that died. If it died while deleting, tracked files can be missing then: `git restore .` brings them back. No folder is ever deleted for having such a name.

An edit deep inside an ignored folder that may go (a `node_modules`, a `target` with its tag) leaves no trace that is looked at, and goes with the folder. That includes a git clone in there with commits of its own.

The answer is `{ path, branch? }`. `branch` is the one that went too: the branch `create` made, while it is still checked out there and is not the default branch. A branch that was there before the worktree stays, and so does one that got a commit in the meantime. A worktree whose folder was deleted by hand goes as well, unless git still has staged changes of it or the repository of a submodule, or the folder was not beside the main checkout: it may be on a disk that is not connected.

`shell::worktree::sweep` does the same for every marked worktree of one repository:

| Field | Meaning |
|-------|---------|
| `path` | Any folder in the repository, or in one of its worktrees. |
| `in_use` | Required: every folder a chat still works in, as absolute paths. A worktree that is one of them, or has one inside, stays. A folder further up, such as the home folder, keeps nothing: a worktree can vanish under a chat up there that only reads in it. |
| `unused_days` | At least 1. Only a worktree last used longer ago than this goes. |

It answers `{ removed: [{ path, branch? }], kept: [{ path, why }] }`. Worktrees without the mark are in neither list. The last use is the newest time of: git's files for the worktree (`HEAD`, its log, the index, the last fetch and commit message), the mark, which `create` renews when it hands out a worktree that is there already, the worktree's folder, and the files and folders directly in it. A worktree that cannot be read, or whose times cannot be told, stays.

With `dry_run: true` both give the same answer and change nothing. A removal that broke off before is only named then, and set right by the next call without it.

## Cloning a repository (`shell::repository::*`)

`shell::repository::clone` brings a repository onto this computer. It answers at once, the clone goes on in the background, and `shell::repository::on-changed` tells how far it is. The functions are internal: another worker offers them to people and agents.

| Field | Meaning |
|-------|---------|
| `url` | `https://…`, `ssh://…` or `git@host:path`; the address of one of the repository's pages (a file, a branch, a pull request); or `owner/name` for GitHub. |
| `path` | The folder it gets, as an absolute path. Its parent has to be there and inside `fs.host_roots`; the folder is new or empty. Not a `.git`, by any spelling, not inside a bare repository (git would take files of the new one for its own), and not in this worker's data folder. |
| `key` | Any text. A second call with it gives the same clone, whatever became of it (`created: false`). |
| `older_files_later` | Default `false`. `true` fetches older versions of files when they are needed, which takes the network later. |

A clone's status is `{ id, url, login_removed, path, older_files_later, state, revision, stage?, percent?, received_bytes?, bytes_per_second?, heard_at, started_at, ended_at?, failure?, found?, account? }`:

- `state`: `waiting` (three run at once, the others wait in line), `running`, `done`, `failed`, `stopped`, or `interrupted` when the worker ended in the middle.
- `stage`, while it runs: `connecting`, `counting`, `receiving`, `resolving`, `checkout`, `finishing`, with `percent` of that stage. `heard_at` is when git last said something; after a while without a word a speed is none any more. Times are in milliseconds since 1970.
- `failure`: `{ reason, message }`. `message` is for a person. `reason` is `no_network`, `not_found` (or the login cannot see it), `login_refused` and `other_repository` (both only with an account), `unknown_host`, `address_refused`, `no_room`, `too_large`, `too_slow`, `target_taken`, `stopped`, `interrupted` or `failed`.
- `found`, once it is `done`: `{ branch?, empty, files, submodules, submodule_count, placeholders?, renamed_to? }`. `submodules` names the folders of repositories inside it (up to 100), `placeholders` counts the files Git LFS would have to download, and `renamed_to` is the address the server led to on the same host when the repository has a new name.

**The repository is a stranger's.** Nothing of it runs: hooks, templates and filters are off for the clone, also those the person set up for all repositories. Submodules are not fetched, as the repository chooses their addresses, and Git LFS files stay placeholders. Git only follows `https` and `ssh`, after the person's own `insteadOf` rules too, and no redirect by itself: when the server leads to another address, that is looked at like one somebody typed, and asked only when it is on the same host and port, up to five times. Any other host the server names is in the `message`, for the person to clone from there. In names the repository or its server chose, control characters and those nobody sees are replaced in the answer. A repository that claims more files than `repositories.max_files` is refused before one of them is written. It never asks for a password or about an unknown ssh key, but fails. Git 2.31 or newer is needed, as an older one ignores these settings. It uses the login git has on this computer; one in `url` is taken out, not used and not stored (`login_removed`).

**Which hosts.** `repositories.hosts` names the only hosts a clone may go to; empty, the default, allows every one. `github.com` stands for https on the usual port, `git.example.com:8443` for https on that one, and ssh is only open for an entry such as `ssh://git.example.com`. The address somebody gives is checked at once (`S210`). Before git goes anywhere, so is the one the person's own `insteadOf` rules make of it, and each one a server leads to (`address_refused`). For ssh the name counts as it is written: `~/.ssh/config` can still lead it to another machine. An entry that names no host opens nothing. The list counts for the clone: a later `git fetch` or `git pull` in that folder goes by the person's own git, and so do older files that git gets by itself after a clone with `older_files_later`.

**The folder.** Git fills a folder `.iii-cloning-…` beside `path`, a new one for each attempt, and that gets its name at the very end, when `path` still is free. After a failure, a stop or a crash that folder is deleted, recognised by its number on the disk, not by its name. A git that outlived a killed worker is ended first, recognised by when it started. On Windows none outlives it: there git ends with the worker, and with all it started. What this worker knows of its clones is in `data/shell/clones`; one that ended is forgotten after 30 days. A clone whose note cannot be read after a restart is in no list; nothing of it is deleted, and the worker's log names the note.

**Limits.** Before it starts and once a second while it runs, `worktrees.keep_free_mb` has to stay free. `repositories.max_size_mb`, `stall_secs` and `max_secs` end one that is too large or too slow. A counter or a size that moves counts as progress. That includes the server's own counters while it packs, which can take long; for a server that makes them up, `max_secs` is the limit.

## A new repository (`shell::repository::create`)

`shell::repository::create` makes a folder with a git repository, a `README.md` and a first commit, from nothing but a name. Like the clone functions it is internal. It answers when it is done, which can take a minute when the commit hangs, so call it with a longer timeout than that.

| Field | Meaning |
|-------|---------|
| `name` | Any one line of text. It becomes the title of the README. |
| `parent` | The folder the new one goes into, as an absolute path without `..`. It is made when it is missing. The same places are allowed as for a clone. |
| `key` | Any text. A second call with it gives the same answer instead of a second folder. It is remembered for 30 days (`data/shell/created`), and belongs to one name. When its note is there but cannot be read, the call refuses with `S216` and names the file. |

It answers `{ path, branch, commit?, commit_failure? }`:

- `path`: the new folder. Its name is a plain form of `name`: small letters, digits and dashes, at most 64 of them ("Größe & Büro" is `grosse-buro`), or `project` when nothing is left. When that is taken, `-2`, `-3` … up to `-100` follows.
- `branch`: what `init.defaultBranch` says on this computer, otherwise `main`.
- `commit`: the first commit, or `commit_failure`: `{ reason, message }` when there is none. The rest is there all the same, with the README staged. `message` is for a person. `reason` is `no_identity` (git has no `user.name` and `user.email`; none is made up, and git's settings are not changed), `timed_out` (given up after 30 seconds, as when a key asks for a password) or `refused` (by a hook, by the program that signs, or by git). What they said is not in the answer, as a login or a token can be in it: `git commit` in the new folder shows it.

The repository is the person's own, so their templates, hooks and signing count for that commit. Git gets the environment every command of this worker gets: a signing key in an ssh agent needs `SSH_AUTH_SOCK` in `env.allow`.

Nothing is made when git is missing (`S223`), when less than `worktrees.keep_free_mb` is free (`S227`) or when the folder may not go there. When it breaks off later, the folder this call made is deleted, unless something else is in it by then: a file, another README, a commit, a stash or a remote. Then it stays, and the error says so. A `parent` that was made stays too. A README that is there already is never written over.

At the limit git and its hooks are asked to end, and killed a second later. What has left git's process group, such as a password window, is not ended. On Windows they are killed at once, so a lock of git's can stay.

One call at a time works with a `key`, also when two workers overlap: the next one waits up to 90 seconds (`S216` after that). When a worker was killed after it had noted the folder, the same `key` goes on in it. If that does not work, or something else is in it by then, the folder stays as it is and a new one is made.
### Cloning with an account

`shell::repository::clone-with-account` clones a private repository of github.com with the login the [`github`](../github) worker has. It takes what `clone` takes, and:

| Field | Meaning |
|-------|---------|
| `account` | `"github"`, the only one so far. |
| `repository_id` | Optional: the number the repository has at GitHub, from the `account` of an earlier clone. When another repository has the name by now, nothing is cloned (`other_repository`). |

`older_files_later` is refused: git would have to ask again later, without the login.

**Git never has the login, and neither does this worker.** The github worker opens a relay for this one clone: a port on 127.0.0.1 through which git can fetch this one repository, and which adds the login on its way to GitHub. What opens the relay is a secret that this worker makes anew each time. It goes to git in its environment, not on the command line, and to the github worker only as a SHA-256, so that no trace of the call can open anything. Before git starts, the relay has to prove that it is the one that was opened for this secret, and git has to say that it would really go there, whatever the person's own `insteadOf` rules are. A proxy in the person's settings or environment gets nothing of it, and no credential helper is asked.

The relay closes as soon as git has fetched, and in every other way a clone can end: a failure, a stop, the end of this worker. Only then are the files written, by a git that knows nothing of a relay. The repository keeps its real address. Nothing about the relay is written to disk; `retry` opens a new one, also after a restart.

The status says with whom it was cloned, `account: { worker, login?, repository_id?, full_name?, address? }`:

- `login` is the name of the account, and `repository_id` the number that stays when the repository gets another name. A new name is in `found.renamed_to`. Another try only takes the repository with the same number.
- `full_name` (`owner/name`) and `address` (`https://github.com/owner/name`) are what GitHub gave with that number, while the status's `url` stays what was asked for. A program that fetches this repository later should go by these and not by the folder's `.git/config`, which anything that works in the folder can change. They are kept for as long as the clone is: until `forget`, or until the first start of this worker 30 days after the clone ended.

When the github worker has no token of its own (its `token` is empty, and gh uses the login of the computer), nothing is cloned (`login_refused`): with this account always means this account. `clone` uses the login git has on this computer.

**Who may call it.** The person, on a screen of iii: the ADE's page or one of the iii apps, by the name the engine knows the connection under and by what it hosts, as `iii-cloud` does: at least one function, and only handlers such a screen has. A call of an agent's, one through an observer and one of any other worker is refused (`S210`), and so is `retry` of such a clone. The rules of `iii-permissions.yaml` deny all of `shell::repository::*` to agents too.

**What it does not do.**

- Both workers have to run on the same computer. If they do not, the relay cannot prove itself and the clone fails before git starts.
- The github worker opens relays for the worker called `ide` in its own namespace alone. In plain iii any program that reaches the engine can take that name while this worker is away. One that takes the name of a screen and copies its handlers as well passes for a screen.
- The proof shows that the relay knows the secret's SHA-256, not the secret.
- Other programs of the same user can read git's environment while it fetches, and with the secret in it fetch the same repository until the relay closes. They can read the cloned folder as well.
- Later fetches and pushes in the cloned folder use the login git has on this computer. Submodules and Git LFS files are not fetched, as with `clone`.
### Bringing one back

`shell::worktree::restore` takes the folder of a worktree that is gone, or a folder that was inside it, and makes the worktree again in the same place, so that a chat can go on where it was. It looks for the repository beside that folder and takes the first of these:

1. **Git still lists the worktree:** only its folder was deleted, by hand. It is filled again from git's index, so what was staged is there. Edits that were not staged are gone. After an unfinished merge the files with conflicts are missing, and `note` says how to get them.
2. **`remove` or `sweep` took it.** Before they drop the branch they leave a ref, `refs/iii/worktrees/<folder>/<branch>`, at its last commit; without one the branch stays. The worktree comes back on the branch it was on, at that branch's newest commit. A branch that went too is made again at the kept commit, and belongs to the worker as before. A worktree on no branch leaves no ref.
3. **Exactly one branch fits the folder's name,** after a `git worktree remove` by hand.

The ref goes when the worktree is back and has that commit, or when `create` makes another one in the same place. There is one for each place: the next removal there takes it over. It keeps the commit from git's own clean-up, for as long as it is there. No branch list shows it, and a plain push or fetch leaves it alone, but `git push --mirror` takes it along, and `git fetch --prune` in a mirror clone deletes it. To drop all of them: `git for-each-ref --format='delete %(refname)' refs/iii/worktrees | git update-ref --stdin`.

`S223` means nothing is known of a worktree there. `S210` means it can't come back right now: its branch is checked out somewhere else, it was on no branch, it is locked, or its folder is there. Ignored files such as `node_modules` don't come back. With `dry_run: true` nothing is made.
## What a repository says about its project (`iii.project.json`)

A repository can suggest how its project looks, so nobody has to set it. Put an
`iii.project.json` at the top:

```json
{
  "name": "Acme Web",
  "color": "teal",
  "icon": "brand/mark.svg"
}
```

| Field | What it may say |
|---|---|
| `name` | At most 40 characters, none of them invisible. |
| `color` | One of `blue`, `purple`, `teal`, `green`, `amber`, `rose`, `peach`, `periwinkle`, `coral`, `matcha`, `orchid`, `titanium`. |
| `icon` | The path of a picture in the repository, never an address: a PNG, JPEG, WebP, ICO or a safe SVG, at most 256 KB, 2048 pixels a side where it is made of pixels, and not longer than 2:1. |

All three can be left out. Comments and a comma after the last entry are fine.

- **It only suggests.** The console fills in the name and colour when a folder
  is added as a project, and whatever a person enters wins. A project that is
  there already keeps both. The icon shows wherever nobody chose another one.
  A changed one can take twenty minutes to show.
- **It can't set anything else.** Accounts, permissions, environment values,
  keys, MCP servers and folders are a person's to set.
- **What doesn't count is named.** One wrong or unknown field is left out and
  the others count. A file that is broken or larger than 64 KB counts for
  nothing. **Edit project** says which, with the line of a mistake.
- **`version`, `scripts`, `skills` and `worktree`** may stand in it. Nothing
  reads them, and they aren't named as mistakes.
- **Several folders:** the first one with an `iii.project.json` gives name and
  colour. The icon is the first folder's that has any.
- **`t3.json`:** where no folder has an `iii.project.json`, T3 Code's file is
  read by the same rules, with its `iconPath` as the icon.

The console reads it with `shell::workspace::project-file`, which agents can't
call.

## Two surfaces, one contract

`shell::fs::*` and `coder::*` are two views of the same filesystem, served by
this one worker under ONE policy: the same jail (`fs.host_roots`), the same
unjailed opt-in (`fs.allow_unjailed`), the same protected globs
(`code.non_accessible_globs`), the same operator denylist
(`fs.denylist_paths`), and — since 0.10.0 — the same error-code semantics
(equal digits, equal meaning) and the same existence redaction (a denied path
reads exactly like a missing one on both surfaces).

They differ in ergonomics, and each operation has a twin:

| Task | `coder::*` (agent-ergonomic) | `shell::fs::*` (byte-level) |
|---|---|---|
| read | `coder::read-file` — inline text, windowed, batched | `shell::fs::read` — streams bytes via channel |
| create | `coder::create-file` — batched inline text | `shell::fs::write` — inline or streamed, modes |
| edit | `coder::update-file` — line ops + regex, post-apply echoes | `shell::fs::sed` — regex replace across files |
| delete | `coder::delete-file` — batched, per-entry errors | `shell::fs::rm` — single path |
| list | `coder::list-folder` / `coder::tree` — paginated, noise-filtered | `shell::fs::ls` — single directory, paginated |
| move | `coder::move` — batched, cross-root copy+delete | `shell::fs::mv` — single path |
| search | `coder::search` — budgeted, context lines | `shell::fs::grep` — raw matches |
| introspect | `coder::info` — mode, roots, caps, globs | `shell::fs::stat` — one path's metadata |

Conventions (hold these when adding functions to either surface):

- **Batching**: `coder::*` operations are batched with per-entry error
  isolation. `shell::fs::*` point operations are single-path (`write` and
  `sed` are the historical exceptions).
- **Naming**: `coder::*` uses verb-noun kebab (`read-file`); `shell::fs::*`
  uses the unix tool name (`read`, `ls`, `mv`). Follow the surface you are
  extending.
- **Errors**: one `{ code, message }` envelope; C/S codes with equal digits
  mean the same failure class (see [Errors](#errors)). Redaction: never let
  a denied path read differently from a missing one.
- **Discovery**: `coder::info` is the agent-facing contract report.
  `shell::config-status` (reload health), `shell::workspace::*` (console
  working-directory picker, the explorer's chunked byte reads, the icon or
  logo in a project's repository and
  [what the repository says about its project](#what-a-repository-says-about-its-project-iiiprojectjson)) and
  `shell::turns::*` (per-session change history and its `revert`) are
  operator/console control plane, not functions for agents to call.
- **Sandbox**: `shell::fs::*`/`shell::exec` accept `target: sandbox`;
  `coder::*` is host-only.

## Turn history retention

The IDE reconciles its private turn snapshot repositories at startup, after
`session::on-deleted`, and every five minutes. It removes refs that no retained
turn references, and removes a repository when it has no retained snapshots or
other refs. Session records are removed only when `session::get` confirms the
session is absent. A missing workspace alone does not discard its history.
Unavailable session lookups preserve history and are retried; corrupt local
records defer reconciliation, including records that omit the `turns` field.
Lookup failures are limited to three per pass, and subsequent passes resume
after the last checked session. A failed repository is left for retry while
other repositories are processed. Foreign refs and their symbolic target chains
are preserved, including root refs such as a detached `HEAD` and `ORIG_HEAD`.
An unborn `HEAD` does not prevent orphan repository cleanup.

Pruning a turn or changing its root commits the updated record immediately;
background maintenance releases the obsolete refs without adding Git cleanup
to the session update. The worker logs the number of records, refs and
repositories removed, and reports repository failures separately.

`turns.max_blob_bytes` limits the separate pre-image blob store under `objects/`.
It is not a quota for the Git repositories under `repos/`: valid snapshots remain
available for review and revert. Objects released from a shared repository are
reclaimed by Git's normal garbage collection; an orphan repository is removed
with all of its packs and indexes.

The real-engine regression requires Git 2.45 or newer on `PATH` for its
`for-each-ref --include-root-refs` inventory. It checks this capability before
creating fixtures or starting the engine. This is a test-only requirement;
production reconciliation does not use that option.

To run the startup and session-deletion regression with a real engine and worker:

```sh
cargo build --locked --release --bin ide
III_BIN="$(command -v iii)" III_IDE_BIN="$PWD/target/release/ide" \
  cargo test --locked --test turn_retention -- --ignored --nocapture
```

The test starts an isolated engine and uses temporary repositories and a controlled
session catalog. Set `III_IDE_BIN` to the actual binary path if Cargo's target
directory is overridden.

## Observable functions

The worker hosts five event functions. Each is private (only this worker
calls it) and its handler returns the event it is called with, so its
observers observe the event. iii delivers each call to the observers that
want it.

| Function | Called when | Args | Event |
|---|---|---|---|
| `shell::on-job-finished` | A background job finishes, is killed, or fails. An observer with a `job_id` added after its job finished receives the retained completion once it is accepted, from a call only that observer receives. | `{ job_id? }` | `{ job_id, argv, status, exit_code, started_at_ms, finished_at_ms, duration_ms, stopped_by? }` |
| `shell::servers::on-changed` | The running servers changed. A new observer gets the answer as it is once it is accepted. While somebody observes, the machine is read every 3 seconds, once for all observers; else it is not read at all. A server leaves when it was missing twice, so that a restart doesn't show. An answer that couldn't be sent is sent in the next round, as it is then. Keep the highest `read_at_ms`: two answers can arrive the other way round. No server has its `session_id` or `job_id` here; ask `shell::servers::list` for them. | `{ all? }` | [`{ servers, supported, read_at_ms, localhost? }`](#running-servers-shellservers) |
| `shell::on-changed` | A file or directory under the observed directory changes. | `{ path, include_ignored? }` | `{ path, kind, root, dir, ignored }` |
| `shell::on-git-changed` | The repository `args.path` sits in changes state: HEAD, the index, refs, another worktree, or the repository itself appearing or going (a path in no repository is watched for a `.git`). One call per ~200 ms batch. `.git` is what `shell::on-changed` leaves out. | `{ path }` | `{ path, worktree?, git_dir?, common_dir?, changes: ["head" \| "index" \| "refs" \| "worktrees" \| "repository"] }` |
| `shell::repository::on-changed` | A clone moves on (at most twice a second) or its state changes (at once). An observer with an `id` also gets how that clone stands right away. | `{ id? }` | the clone's status, see [Cloning](#cloning-a-repository-shellrepository) |
| `shell::on-worktree-changed` | A linked git worktree of the repository `args.path` sits in was made (its checkout is complete), moved or removed, by whatever way: a terminal, an editor, an agent, a worker. One call per worktree. | `{ path }` | `{ event_id, path, change: "created" \| "moved" \| "removed", name, folder, previous_folder?, branch?, head?, repository }` |
| `shell::turns::on-changed` | A session's change history (`shell::turns::list`) is stored again: a turn opened or closed, a change recorded. At most one call per session per ~200 ms. | none; filter on `input.session_id` | `{ session_id }` |

An observer of `shell::on-changed`, `shell::on-git-changed` or
`shell::on-worktree-changed` whose `path` the path policy refuses, or that is
not a directory, is rejected with `INVALID_PATH`; one whose watcher does not
start is rejected with `WATCH_FAILED`.

`shell::on-worktree-changed` follows git's own list of worktrees:

- Names, branches and folders come from the repository. Characters that show
  nothing or turn the text around them are written out (`\u{202e}`).
- A repository with more than 500 linked worktrees isn't followed.
- `removed` comes when git drops the entry: at once with `git worktree remove`,
  but for a folder deleted by hand only when `git worktree prune` runs (`git gc`
  runs it too, for entries older than three months). In the same way, a folder
  moved by hand counts as `moved` once git knows, for example after
  `git worktree repair`.
- Worktrees made before the watch opened are not told, and neither is what
  happens while the worker is away. Observe first, then read
  `git worktree list`.
- Observe with the main checkout's folder. A watch on a worktree's own folder
  may end with that folder, before git drops the entry.
- `event_id` is the same for every observer of the repository. An observer that
  must act once skips an id it has seen.

One observer per consumer pattern:

```ts
// each target receives the Observed envelope; the event is its `output`

// observe one background job, once
iii.observe(
  { function_id: 'shell::on-job-finished', args: { job_id }, capture: ['output'] },
  'builds::on-job-finished',
  { max_fires: 1 },
)

// follow a directory
iii.observe(
  { function_id: 'shell::on-changed', args: { path: '/some/dir' }, capture: ['output'] },
  'indexer::on-file-changed',
)

// set up every new worktree of a repository
iii.observe(
  {
    function_id: 'shell::on-worktree-changed',
    args: { path: '/some/repo' },
    filters: { 'input.change': { $eq: 'created' } },
    capture: ['output'],
  },
  'setup::on-worktree', // gets { output: { folder, branch, ... } }, e.g. to install packages in `folder`
)

// follow one session's change history
iii.observe(
  {
    function_id: 'shell::turns::on-changed',
    filters: { 'input.session_id': { $eq: sessionId } },
    capture: ['output'],
  },
  'review::on-turns-changed',
)
```

### Background job completion (`shell::on-job-finished`)

Choose a job ID, observe its completion, then start the job with
`shell::exec_bg` using that same ID. The observer tells you when the job
ends without polling `shell::status`.

`shell::exec_bg` accepts an optional `job_id` on both host and sandbox targets.
It must be a string containing at least one non-whitespace character. Omitting
it or passing `null` generates a `job-<UUID>` ID. A supplied ID is reserved
atomically before the command starts or the sandbox execution request is
sent. If that ID already belongs to a running job or a retained finished job,
the request is rejected without executing the command or changing the
original job.

IDs belong to one worker process. Generate a fresh, globally unique ID for
every execution, even after an older record has been pruned. This field is
not an idempotency key: resubmitting an ID does not resume or return its
original job.

`started_for` is for a page that starts a command for a person, such as a
project's script: the iii session id of the chat to show it with. The command's
server is then listed with that chat, and its agent may stop it
([Running servers](#running-servers-shellservers)). The job isn't the chat's own,
so stopping the chat leaves it running. A call that already comes from a chat keeps
that one, and a sandbox job has none.

The function's args accept one field:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `job_id` | Optional string | Every job | Receive the named job's completion. Omit it to receive future completions of all background jobs in this worker process. |

An observer with a `job_id` also receives the result if its job has already
completed, including a job that finished before `shell::exec_bg` returned.
Once iii accepts the observer, the worker calls the function again with the
retained event and `{ "for_observer": "<observer id>" }` as the call's
metadata, and the function's match hook gives that call to that observer
alone. iii delivers it as it delivers a live completion: as the `Observed`
envelope with the fields the observer's `capture` asks for, through its
filters and firing. Each observer of a job receives its completion once
each time iii adds it, from the live call or from the replay. An observer
without a `job_id` receives future completions only; it does not replay
existing records.

iii removes an observer from this worker when the observing worker's
connection drops, and adds it again when that worker comes back (it
reattaches, or observes again under the same observer id). An observer
added again after its job finished receives the retained completion from a
replay: for the first time when the job ended while its worker was away,
and a second time when it received the completion before the connection
dropped. An observer with `max_fires: 1` ends with its first delivery, so it
receives the completion once.

For a harness agent, generate a new ID, such as `job-` followed by a UUID.
Call `harness::observe` with that ID and wait for it to return before starting
the job. Save its returned `observer_id` for cleanup if execution cannot
start. Omitting `target` notifies the calling session; sibling workers observe
with their own function as the target, as above:

```json
{
  "function_id": "shell::on-job-finished",
  "args": { "job_id": "<new-unique-job-id>" },
  "once": true,
  "lifecycle": { "expires_in_ms": 3600000 }
}
```

Then call `shell::exec_bg` with the same ID and await its response:

```json
{
  "job_id": "<new-unique-job-id>",
  "command": "pnpm",
  "args": ["build"],
  "cwd": "/path/to/project"
}
```

If `shell::exec_bg` fails before starting a job, the function is never called
for that attempted job. Remove the observer by calling `harness::unobserve`
with the saved observer ID:

```json
{ "id": "<returned-observer-id>" }
```

Set `expires_in_ms` to how long the job should take (one hour in this example):
a one-shot observer without it expires after ten minutes. An expiry notification
reports that the observer ended; it is not a job completion event, and the job may
still be running. Observe again to keep waiting: a job that ended in the gap is
replayed while its record remains in memory.

The job can also start first: call `shell::exec_bg` without `job_id`:

```json
{ "command": "pnpm", "args": ["build"], "cwd": "/path/to/project" }
```

Then call `harness::observe` with the generated `job_id` from the response. A
job that already completed is replayed while its record remains in memory:

```json
{
  "function_id": "shell::on-job-finished",
  "args": { "job_id": "<returned-job-id>" },
  "once": true,
  "lifecycle": { "expires_in_ms": 3600000 }
}
```

The completion event contains:

| Field | Type | Meaning |
|---|---|---|
| `job_id` | String | The ID returned by `shell::exec_bg`. |
| `argv` | Array of strings | The command and arguments as spawned. |
| `status` | String | `finished`, `killed`, or `failed`; never `running`. |
| `exit_code` | Integer or `null` | The process exit code, when available. |
| `started_at_ms` | Non-negative integer | Job start time in milliseconds since the Unix epoch. |
| `finished_at_ms` | Non-negative integer | Completion time in milliseconds since the Unix epoch. |
| `duration_ms` | Non-negative integer | Elapsed milliseconds, clamped to zero if the clock moved backwards. |

The event excludes stdout and stderr. Read captured output with
`shell::status` using `{ "job_id": "<returned-job-id>" }`.

Replay and output retrieval depend on the job record remaining in this
worker's memory. Finished records are pruned after `job_retention_secs`
(default `3600`, one hour after completion), and a worker restart loses them. A
host job of a chat that was still running at the restart comes back without its
output and with `stopped_by: "restart"`: `killed` when it ended with the worker,
`failed` when it was lost sight of; `stderr` then says whether it may still run. Its
`job_id` can be used again. An observer of that job is notified then, unless the id is in
use again by the time it observes; one that stays observing perhaps hears it a second
time. The chat gets a line that names the program.
Observe and retrieve output within that window; a pruned record cannot be
replayed and `shell::status` returns `S211`. Delivery is best effort, without
retries or a durable event history.

#### Background jobs and the worker

A host job that still runs when the worker ends is killed (SIGKILL) with everything
in its process group. On Linux and macOS that also holds when the worker is killed
itself or crashes: a second process, `ide job-guard`, waits for the worker's end and
writes a line for each job it ended to the worker's stderr, with the process number
that the worker's log gives beside the job's id. What a job's command left running when
it ended is not a job any more, and stays. The guard can't help when it is killed too,
for example by `killall -9 ide`.

### Live change feed (`shell::on-changed`)

`shell::on-changed` is backed by a system-level directory watch (FSEvents on
macOS, inotify on Linux, via the `notify` crate). An observer names the
directory in its args:

```ts
iii.observe(
  { function_id: 'shell::on-changed', args: { path: '/some/dir' }, capture: ['output'] },
  'my-worker::on-changed',
)
```

Paths the root ignores — git-ignored inside a repository; `data/`,
`config/`, `.iii/`, `node_modules/` and the root `.gitignore` outside one —
are **not delivered** unless the observer also sets `include_ignored: true`.
A watch on a project root would otherwise fire on the engine's own
`data/observability` and `data/session-manager` writes, i.e. on the
observer's own transcript. The workspace UI opts in to count them.

The worker calls the function once per change, and iii delivers the call to
the observers of the watch that saw it. The engine hands each target its
observer's `metadata`; the harness matches a notification to its `__binding` that
way.

Observers of one directory (and `include_ignored` setting) share one
watch: the first starts it, and the watch stops when its last observer is
removed (the console disposes a closed tab's observer). The watch puts one
OS watch on each directory, `.git` and symlinks left out, and gitignored
trees too unless the observer sets `include_ignored: true`. It takes at most
32768 directories (a sixteenth of the host's `fs.inotify.max_user_watches`
when that is less), breadth-first from the root: on a bigger tree, changes
deeper down go unreported and the worker logs a warning once; the observer
is never refused for it. On macOS one recursive FSEvents watch covers the
whole tree instead. `args.path` goes through the same path policy as every
`coder::*` call — jail containment (`fs.host_roots`), the operator denylist,
canonicalization — and must be a directory: watching a tree is a read of
every filename under it, so a path you can't read is a path you can't watch.

The payload is lean — `{ path, kind, root, dir, ignored }` with `kind` ∈
`created | modified | deleted`, `path` relative to the watched `root`,
`dir` true when the path is a directory (an observer that opens files must
skip those; deleted paths can't be probed and report false), and `ignored`
true when git ignores the path (always false outside a repository). An
observer that wants content asks `coder::read-file`; one that wants the
diff asks git.

Semantics:

- **Catches every writer** — an agent calling `coder::*`, a
  `shell::exec` command's side effects, or an editor outside the engine
  entirely. Nothing is coupled to the harness and no other worker is
  involved.
- **Coalesced**: raw OS events storm, so each watcher batches per path
  in a 200 ms window; kinds merge toward the visible outcome (a create
  plus the write that fills it is `created`, a deletion supersedes what
  came before, a create-after-delete is `created`). `.git` internals
  are filtered — the visible outcome arrives as worktree events of its
  own.
- **Best-effort fan-out**: the worker calls the function without waiting
  for a reply; a slow or absent observer never delays anything.

The console explorer page observes this on its browsed root: the tree and
git panels refresh live, a clean active buffer follows the disk (a dirty
one keeps the user's edits), and the last written file follows the
writer into view as a diff — git baseline in a repo, empty baseline for
created files, the page's last-seen content otherwise. Hidden segments,
noise directories (`target`, `node_modules`, `dist`, `build`, …) at any
depth, and build/temp artifact extensions never steal the view.

## Hot-reload

When the `configuration` worker pushes an updated config, the shell worker swaps in the new security policy and fs backend atomically. A few things to know:

- Each call executes against one consistent runtime snapshot; there is no mid-call config change.
- Already-running background jobs are **not** retroactively re-checked when the policy tightens — they continue under the policy that was active when they were spawned.
- A reload that widens the jail (for example, clearing `host_roots`) succeeds but is logged as a privilege change.
- If the incoming config is invalid or unsafe, the worker keeps the last-good runtime and logs an error. The rejection is also surfaced through `shell::config-status` (a `rejected` outcome with a non-zero `rejected_reloads` count), so the divergence between the central store and the policy shell is actually enforcing is detectable instead of silent. Rejections are kept last-good and not retried (re-fetching returns the same bad value), so they will not retry-storm.
- At boot the reconcile against the configuration worker is **fail-closed**: the worker refuses to start (and exposes no functions) if it cannot confirm the authoritative config, so it never serves a possibly stale security policy.

## Errors

Returned error bodies carry a stable `code` field. Denylist rejections come back as a plain message (`command matches denylist: <pattern>`) rather than an S-code.

| Code | Meaning |
|---|---|
| `S200` | In-VM execution failure on a sandbox target. |
| `S210` | Invalid request: non-absolute path, empty command or pattern, bad octal mode, malformed payload, `sandbox.enabled: false` on a sandbox-targeted call, a `cwd` that is not a directory, an `env` key in the dangerous-key denylist, a malformed `secret_env`, `cwd`/`env`/`secret_env`/`stdin` supplied on a sandbox target (host-only), an inline string `content` on a sandbox-targeted `shell::fs::write`, or both single `path`/`content` and `files` on `shell::fs::write`. |
| `S211` | Path not found, permission denied, matched the protected globs, or under `fs.denylist_paths` — ONE code and wording for all four (redaction: a denied path reads exactly like a missing one). Includes a `cwd` that does not exist. |
| `S212` | Wrong file type for the operation (for example, a file where a directory was expected). |
| `S213` | Path already exists. |
| `S214` | Directory not empty (non-recursive `rm`). |
| `S215` | Path (or a per-call `cwd`) escapes the `fs.host_roots` jail — exclusively a confinement escape; denylist and permission-denied fold into `S211`. |
| `S216` | Generic shell-internal failure: host spawn error, channel error, or a bad engine response. |
| `S217` | Invalid regex passed to `grep`/`sed`. |
| `S218` | `fs.max_read_bytes` / `fs.max_write_bytes` cap exceeded. |
| `S220` | Path (or a per-call `cwd`) is inside an allowed root but outside the session's `fs_scope.root` and grants (`workspace` boundary). |
| `S222` | A scoped host exec under `fs.exec_confinement: landlock` could not be confined (no Landlock: kernel, seccomp, non-Linux); it did not run. Set `fs.exec_confinement: off` to run unconfined. |
| `S223` | `shell::worktree::*` cannot work on this folder: no git repository, no commit yet, a submodule, or a git that is missing or older than 2.36. `shell::repository::create`: git is missing, or older than 2.28. |
| `S224` | `shell::worktree::remove` would lose something; the message says what. Nothing was changed. |
| `S227` | `shell::worktree::create`, `shell::repository::clone` or `shell::repository::create` would leave less free on the disk than `worktrees.keep_free_mb`. Nothing of it is left. |
| `S228` | `shell::repository::clone`: the folder is a clone of this very repository already. |
| `S223` | A secret of `secret_env` could not be read; the command did not run. The message names the reference and the `secrets` worker's code. |
| `S225` | A `shell::worktree::create` was stopped with `shell::worktree::setup::cancel`; nothing it made is left. |
| `S226` | A `shell::worktree::create` failed or was stopped, and its folder is still there: it could not be removed, or git could not be asked about it. The message names it. |
| `S300` | Sandbox VM boot failed (needs a virtualization host: Apple Silicon or `/dev/kvm`). |

Sandbox-forwarded `fs::*`/`exec` errors can also surface engine codes verbatim instead of collapsing to `S216`: `S001`–`S004` (sandbox lifecycle), `S100`–`S102` (image/VM/resource), `S300`, `S400`, and the sandbox router's `S301` (adapter not connected; retryable), `S302` (adapter on another contract major), `S303` (no adapter bound) and `S304` (adapter lacks the operation). Branch on the specific code where relevant; only an unrecognized engine code falls back to `S216`.

## Upgrading to 0.10.0

- **BREAKING: three `coder::*` error codes renumbered** to align with the
  `S2xx` scheme (equal digits now mean the same failure class on both
  surfaces): already-exists `C217` → `C213`; too-large `C213` → `C218`;
  outside-session `C218` → `C220`. Consumers branching on the old numbers
  must update; the approval-gate's jail-scope allowlist ships the matching
  change in the same release wave.
- **BREAKING: `shell::fs::*` existence redaction.** Permission-denied,
  protected-glob (`code.non_accessible_globs`), and `fs.denylist_paths`
  rejections now return `S211` with the same "not found or not accessible"
  wording as a missing path, instead of `S215`. `S215` is now exclusively a
  jail-confinement escape. Callers must not distinguish "missing" from
  "denied" — that distinction was an existence-probing side channel.
- **`coder::*` is permissive when unjailed.** With the explicit opt-in
  (`fs.allow_unjailed: true`, empty `fs.host_roots`) the coder surface now
  follows the same deny-only policy as `shell::fs::*`: absolute paths
  anywhere on the host, the cwd + `/tmp` fallback roots demoted to
  relative-path anchors, and the harness-selected working directory trusted
  as the anchor. `fs.denylist_paths` now applies to `coder::*` in every
  mode. Jailed deployments (explicit `fs.host_roots`) are unchanged.
  `coder::info` reports the effective `mode`.

## Upgrading to 0.8.0

- **BREAKING: `allowlist` removed.** The command allowlist is gone — the
  shell is deny-only now (see [Configure](#configure)); allow/ask policy
  lives entirely in the approval-gate. Any stored config still carrying the
  key, including the inert `allowlist: []` written by older seeds, fails
  closed at boot with a migration hint. Rewrite the stored value to drop it:

  ```ts
  import { registerWorker } from 'iii-sdk'
  const iii = registerWorker(process.env.III_URL ?? 'ws://127.0.0.1:49134')
  const { value } = await iii.call({ function_id: 'configuration::get', payload: { id: 'shell' } })
  delete value.allowlist
  await iii.call({ function_id: 'configuration::set', payload: { id: 'shell', value } })
  ```

  If you seed from a `--config` file instead, just delete the `allowlist: []` line.

- **BREAKING (fresh installs only): the fs jail is unjailed by default.** The
  shipped `config.yaml` now sets `fs.allow_unjailed: true` with empty
  `fs.host_roots` — `shell::fs::*` and `shell::exec`'s per-call `cwd` operate
  against the real filesystem by default (see
  [Zero-config default](#zero-config-default)). This only affects a
  genuinely fresh install or a config that gets nulled — an existing
  deployment with an explicit `fs.host_roots` already in its stored config is
  unaffected; the stored value always wins over the seed. To keep the old
  jailed-to-`/tmp` behavior, set it explicitly:

  ```yaml
  fs:
    host_roots: [/tmp]
  ```

- **The per-call `env` override is deny-only.** `env.allow` no longer gates
  which keys `shell::exec`/`exec_bg`'s per-call `env` may set — only the
  hardcoded dangerous-key list does (see [Per-call `cwd`, `env`, and
  `stdin`](#per-call-cwd-env-and-stdin-host-target)). This is a pure
  widening: nothing that worked before now fails, and no stored config needs
  a rewrite. `env.allow` keeps its other job (forwarding when `env.inherit`
  is false) unchanged.

## Upgrading to 0.7.0

- **BREAKING: env config keys renamed and nested.** The top-level `inherit_env`
  and `allowed_env` keys are replaced by one `env` block — no legacy aliases:

  ```yaml
  # 0.6.x                                # 0.7.0
  inherit_env: true                      env:
  allowed_env: [PATH, HOME, LANG]          inherit: true
                                           allow: [PATH, HOME, LANG]
  ```

  The old keys are **rejected at parse** with a migration hint ("config keys
  removed in 0.7.0: `inherit_env` -> `env.inherit` ..."), because serde would
  otherwise ignore them silently and boot with env forwarding OFF. A stored
  configuration value still carrying the old keys makes the worker fail closed
  at boot; rewrite it via `configuration::set` (id `shell`) with the nested
  shape. **Sequencing matters**: update the binary FIRST, then the stored
  value — writing the new shape while 0.6.x is still running makes the old
  worker hot-reload it, ignore the unknown `env` block, and silently stop
  forwarding env until restart. A **half-migration** (nesting the OLD key
  names under the new block, e.g. `env: { inherit_env: true }`) is also
  rejected — `env` denies unknown fields — rather than silently falling back
  to the wider default `allow` list.
  A `--config` seed file carrying any of these removed keys now **aborts
  boot** rather than warning and falling back to the permissive built-in
  seed; only a genuinely missing seed file falls through gracefully.
- **BREAKING: `fs.host_root` (single-root alias) removed.** The 0.6.x
  one-entry alias for the jail root is **rejected at parse** with a migration
  hint ("config key removed in 0.7.0: `fs.host_root` -> `fs.host_roots`
  (one-entry list)"). Replace it with the list form:

  ```yaml
  # 0.6.x                                # 0.7.0
  fs:                                    fs:
    host_root: /srv/app                    host_roots: [/srv/app]
  ```

  Same fail-closed rationale as the env keys: serde would otherwise ignore
  the stale key and the worker would see no jail configured at all.
- **BREAKING: `code.base_path`/`code.base_paths` removed from the schema and
  REJECTED at parse.** They were inert even before removal — the code
  resolver has taken its roots from `fs.host_roots` since the coder merge —
  but this is a hard migration: "never had an effect" is not an exception. A
  stored value still carrying either fails closed with a hint naming both
  keys, same as every other removed key. Set the jail once via
  `fs.host_roots`.
- **The one-shot coder→shell config migration is removed.** 0.7.0 no longer
  folds a legacy standalone-`coder` configuration entry into the `shell`
  value at boot, and the hidden `migrated_from_coder` marker field is
  REJECTED at parse rather than silently tolerated. Boot also no longer
  probes `configuration::get` for the `coder` entry, so the
  "configuration 'coder' not found" WARN retries at startup are gone.
  **Two distinct upgrade scenarios**:
  - An install that ALREADY has a `shell` entry (it went through the fold
    under 0.6.x, so the entry carries `migrated_from_coder: true`) now fails
    closed at 0.7.0 boot with a migration hint, instead of silently parsing
    past the marker.
  - An install with ONLY a standalone `coder` entry and NO `shell` entry at
    all has nothing to reject — it still boots 0.7.0 with the generic
    permissive `/tmp` dev seed for `shell`, silently, because there is no
    stored `shell` value to fail closed on. The old `coder` roots and
    protected globs are NOT carried over. Boot 0.6.x once first (it performs
    the migration and writes the `shell` entry) before upgrading to 0.7.0 to
    avoid this.
- **`--version` added**, and `--url`/`III_URL` and `RUST_LOG` are now
  documented (see [Running](#running)).
- **Unreachable-engine boot is loud**: one ERROR naming the host/port and the
  fix hint, instead of only the SDK's silent retry WARNs. The probe runs
  detached so it never delays boot.
- **Every config field now carries a schema description**, so the console
  configuration UI documents each knob inline.
- **Command-shaped denylist patterns tolerate a wrapper prefix**
  (`sudo`/`doas`/`nohup`/`env`/`timeout [duration]`, optionally
  path-qualified): `sudo shutdown -h now` trips the tripwire again.

## Upgrading to 0.4.0

0.4.0 is a breaking release. Migrating from 0.3.x:

- **`shell::fs::chmod` response field renamed** `updated` → `entries_changed`; read `entries_changed`. Inbound legacy `{ updated }` from an older engine still deserializes (serde alias), but new consumers should read `entries_changed`.
- **`mkdir`/`rm`/`mv` gained structured fields** (`path`/`already_existed`, `path`/`was_present`, `src`/`dst`/`overwrote`) alongside the original boolean. Additive: existing readers of `created`/`removed`/`moved` keep working.
- **Configuration moved to the central `configuration` worker** (database-style) with hot-reload. `--config` is now a first-boot seed only; the live value from the configuration worker wins once an entry exists. `--manifest` was removed (the interface is collected live).
- **New read-only `shell::config-status`** reports the last hot-reload outcome. Operator/automation only; it is denied to agents.
- **Error envelope: the S-code is now the top-level wire `code`.** Every S-coded failure returns `{ "code": "S211", "message": "no such job: ..." }` with the S-code as the top-level `code`. Previously the code was buried — handlers returned the `{code,message}` JSON stringified into `message` under the generic `invocation_failed` code. Consumers that branched on `code == "invocation_failed"` or parsed the embedded JSON out of the message must update to read `error.code` directly.
- **Host background jobs are unbounded by default.** A host-targeted `shell::exec_bg` job runs until it exits or `shell::kill` terminates it — long installs, builds, dev-servers, and tails are not killed. To force-kill a runaway host bg job, set a positive `max_bg_timeout_ms` (new operator config field, default `0` = unbounded; separate from `max_timeout_ms`, which bounds foreground `shell::exec`); a job that exceeds it is killed and its status becomes `killed`. Sandbox jobs still honor `timeout_ms`.
- **Per-call `env` denylist broadened.** The always-rejected key set now includes `HOME` and loader/lookup-path keys (`LD_*`, `DYLD_*`, `GCONV_PATH`, …) **and** interpreter/shell startup-file keys (`BASH_ENV`, `ENV`, `PYTHONSTARTUP`, `PERL5OPT`, `RUBYOPT`, `NODE_OPTIONS`). These are rejected even if listed in `allowed_env`. `LD_*`/`DYLD_*` are matched by family prefix, so a loader variable not in the explicit list is still rejected. Note that `HOME` is in the default `allowed_env` for the worker's own forwarded env but is **not** settable per-call.
- **Sandbox-forwarded fs/exec errors can now surface engine S-codes** that 0.3.7 collapsed to `S216` — e.g. `S001`–`S004` (lifecycle), `S100`–`S102` (image/VM), `S300`, and `S400`. Branch on the specific code where relevant.

## Troubleshooting

- **`fs.host_roots is empty ... refusing to start unjailed`**: set `fs.host_roots` to at least one directory, or set `fs.allow_unjailed: true`.
- **`S215 path escapes the fs jail roots` on a path inside the jail**: a symlink in the path resolves outside the jail. Resolve it yourself, or move the target inside a jail root.
- **`S300` on a sandbox target**: the host cannot boot microVMs. Sandbox execution requires Apple Silicon or `/dev/kvm`.
- **Worker never connects**: the engine is not running or not bound on the configured `--url`. Start the engine first; the default WebSocket port is 49134.
- **`config keys removed in 0.7.0: ...` at boot or on reload**: the seed file or the stored configuration value still uses the 0.6.x `inherit_env`/`allowed_env` keys (nest them under `env:` as `inherit`/`allow`) or the single-root `fs.host_root` alias (use `fs.host_roots: [<path>]`) — see [Upgrading to 0.7.0](#upgrading-to-070).
- **`` `allowlist` (removed in 0.8.0, no replacement) `` at boot or on reload**: the seed file or the stored configuration value still carries the removed `allowlist` key (even an empty `allowlist: []` trips this) — see [Upgrading to 0.8.0](#upgrading-to-080) for the fix.
- **A relative path (including `~`) passed to `shell::fs::*`/`cwd` behaves unexpectedly**: paths are never shell-expanded. `~` is not resolved to your home directory — when jailed, a relative path (including one starting with `~`) resolves against the primary `fs.host_roots` entry, so `~/foo` is interpreted as a path literally named `~` under that root, not your home directory; when unjailed, only absolute paths are accepted at all, so a relative path (including `~/foo`) is rejected outright. Pass an absolute, already-expanded path instead.

For the threat model, streaming wire shapes, and contributor build steps, see [ARCHITECTURE.md](ARCHITECTURE.md).

## License

Apache 2.0 — see [LICENSE](https://github.com/iii-hq/workers/blob/main/LICENSE).
