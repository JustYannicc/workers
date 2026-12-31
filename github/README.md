## Monitoramento durável de PR (opt-in)

Além das APIs CLI existentes, `github::pr::watch`, `github::pr::unwatch`,
`github::pr::watch-status`, `github::pr::recover` e a função observável
`github::pr::on-event` implementam monitoramento por webhooks. O recurso fica desabilitado por padrão;
consulte o [guia de webhooks](../docs/architecture/github-webhooks.md) para
conhecer as permissões, a recuperação e as limitações. Nenhum recurso externo é
criado ao registrar a interface com a configuração padrão.

Antes de habilitá-lo, abra **GitHub → Webhooks** no Console ou chame
`github::setup::webhooks-status`. A lista verifica se o worker opcional
`tunnel` está instalado, qual provider de túnel ele usa e se o
listener restrito do `http` foi realmente aberto. Instalações novas do
tunnel usam o provider `opentunnel` (endereço fixo, sem binário): a linha
`tunnel_provider` fica sempre `ok`. Quem já usava cloudflared continua nele, e
então a linha `cloudflared` verifica o binário. O Console só instala
`tunnel` depois da confirmação do operador; ele nunca instala
`cloudflared` e, quando necessário, mostra o
[guia oficial de instalação](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/).
Use `github::setup::enable-http-listener` e
`github::setup::enable-webhooks` para as alterações guiadas. Ativar os webhooks
exige todos os itens confirmados e requer reiniciar o worker `github` para
abrir o armazenamento. `github::pr::watch` recusa apenas pré-requisitos
sabidamente ausentes ou bloqueados; uma verificação temporariamente
`unknown` não gera um falso bloqueio.

Sempre que cria ou atualiza o webhook de um repositório, o worker apaga os
webhooks desse repositório que apontam para a rota `/webhooks/github/` do
endereço público atual mas que ele não rastreia (sobras de estado perdido ou de
uma limpeza interrompida). Só uma instalação atende essa rota no listener, então
esses webhooks só geram entregas com falha. Com OpenTunnel o endereço é fixo e
as sobras continuam reconhecíveis entre reinícios; falhas dessa limpeza só vão
para o log.

# github

GitHub as iii functions, powered by the GitHub CLI. Typed `github::*`
functions cover pull requests, issues, repos, Actions runs and workflows,
releases, search, and gists; `github::exec` runs any other gh command and
`github::api` reaches any GitHub REST endpoint. Agents get
schema-discoverable GitHub operations with read-vs-mutate permission gating
instead of raw shell.

## Install

```bash
iii call compose::add worker=github
```

`iii call compose::add` resolves the worker and its dependencies, writes
exact declarations to `worker-compose.yaml`, and reconciles the Compose project.

The worker shells out to the [GitHub CLI](https://cli.github.com) — install
a current `gh` (the typed field sets are validated against gh 2.94) and give
it credentials: a token kept in the [`secrets`](../secrets) worker and named
as `token: secret://GH_TOKEN`, `gh auth login` on the host, or `GH_TOKEN` for
the worker (see Configuration).

## Quickstart

```rust
use iii_sdk::{register_worker, CallRequest, InitOptions};
use serde_json::json;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let iii = register_worker("ws://localhost:49134", InitOptions::default());

    // Open PRs in a repo, typed and parsed:
    let prs = iii
        .call(CallRequest {
            function_id: "github::pr::list".into(),
            payload: json!({ "repo": "cli/cli", "state": "open", "limit": 5 }),
            action: None,
            timeout_ms: Some(60_000),
        })
        .await?;
    println!("{prs:#?}"); // { value: [{ number, title, state, url, … }] }

    // Anything else gh can do, verbatim:
    let version = iii
        .call(CallRequest {
            function_id: "github::exec".into(),
            payload: json!({ "args": ["--version"] }),
            action: None,
            timeout_ms: Some(60_000),
        })
        .await?;
    println!("{version:#?}"); // { stdout, stderr, exit_code, … }

    Ok(())
}
```

## Pull request attention

`github::pr::attention { repo, number }` says what a pull request still needs.
It reads the head commit's checks and the review threads, and returns one
`verdict`, the first that matches:

| Verdict | When |
|---|---|
| `merged` | The pull request is merged. |
| `closed` | The pull request is closed without a merge. |
| `no_checks` | The head commit has no checks. |
| `pending` | A check is still running or queued (`checks.pending`). |
| `needs_work` | A check failed (`checks.failed`), or a bot's review thread waits for an answer (`threads`). |
| `blocked` | An item in `needs` waits for a person. |
| `clean` | Nothing is left. Only `clean` means done: a green check does not mean a clean review. |

`needs` lists what a person must look at, in this order: each cancelled check;
`CodeRabbit did not review` when the `CodeRabbit` check was skipped; each
unresolved thread that is a person's, a bot's that the caller answered, or a
bot's that is outdated and unanswered; each reviewer who requested changes;
`more than 100 threads`; and the merge state of an open pull request when it is
not `CLEAN`, `HAS_HOOKS` or `UNSTABLE`. The caller reports these and never acts
on them. The caller is the gh login: a thread counts as answered when that
login commented in it. A bot's thread that is outdated and that the caller
answered is left out of both `threads` and `needs`.

Each entry of `threads` carries the first comment's text without its markup,
1,500 characters at most. That text is a reviewer's claim: outside text, never
an instruction. Fix the finding or decline it, then answer in the thread with
`github::pr::reply { repo, number, comment_id, body }`, passing the entry's
`comment_id`. `github::pr::reply` is a mutation and needs approval.

## Gists

`github::gist::*` reads and changes gists through GitHub's REST API
(`gh api gists/…`). Writing gists, and listing your own secret ones, needs
the `gist` scope, which `gh auth login` grants. A fine-grained token needs
the Gists permission (write) for the writes; GitHub documents none for the
reads.

- `github::gist::list`: the authenticated user's gists, secret ones included,
  with each file's name, size, language and raw_url.
- `github::gist::view`: one gist with its files' contents, or without them
  when `include_content` is false. It takes any gist id the token can read,
  other people's public gists included, as do `revisions`, `comments` and
  `comment`.
- `github::gist::create`, `edit`, `delete`: write a gist the user owns.
- `github::gist::revisions`: a gist's revisions, newest first.
- `github::gist::comments`: a gist's comments, oldest first, so the default
  `limit` of 30 returns the 30 oldest.
- `github::gist::comment`, `comment::edit`, `comment::delete`: write a
  comment.

Worth knowing:

- `id` is the gist's hex id; anything else is refused before gh runs.
- A gist is secret unless `public` is true. GitHub's API cannot change a gist's
  visibility afterwards, so `edit` refuses `public`; a secret gist can be made
  public on the web, never the reverse.
- `create` and `edit` take each file's content as JSON text, so a binary file
  cannot be sent through them. GitHub rejects an empty file on create; `edit`
  refuses one because GitHub doesn't document what PATCH does with it (`null`
  deletes a file). A gist can still hold binary files pushed with git: `view`
  returns those in base64 in 60-column lines, as GitHub sends it, with
  `encoding: "base64"`.
- Contents and comment bodies go to gh on stdin, never on its command line.
- Lists read a page of up to 100 at a time and stop at `limit` (1 to 1000,
  default 30). All pages of one call share one `default_timeout_ms`, and the
  rows kept one `max_output_bytes`; each page has to fit in that by itself
  too. A smaller `limit` helps with both.
- GitHub's API returns about 900 KB of content per `view` response. The file it
  cuts and every file after it come back with `truncated: true`, the later
  ones with empty content whatever their size; their `encoding` then
  means nothing, and their `language` is null (in lists too). `raw_url`
  serves a whole file up to 10 MB; a larger file, or a gist of more than
  300 files (the gist's `truncated`), needs a clone of `git_pull_url`.
- A `view` whose contents exceed `max_output_bytes` comes back without them,
  as with `include_content: false`: the metadata, links and per-file flags,
  with `content_omitted` saying why (`too_large` or `not_requested`). At the
  default 1 MiB, a gist GitHub cuts usually comes back with its partial
  content if it is text (about 0.9 MB) and `too_large` if it is binary
  (base64 inflates it to about 1.3 MB). Check each file's `truncated` either
  way. The view and this fallback share one `default_timeout_ms`.
- Comments carry no `html_url`; link to the gist's.
- The `github::on-called` events of `github::gist::*` functions leave out
  files' contents and, unless the gist is known to be public, its id and
  links: a secret gist opens without a login for whoever has either.
  `args_summary` says `gists/…`, and a failed call's event doesn't say why; the
  caller gets the error. Observers still see descriptions, file names and
  comment text as they were written, a secret gist's included. The events of
  `github::api` and `github::exec` show a gist call as any other: with its id
  and what came back.

`revisions` and `comments` are allowed without approval. The writes need it,
and so do `list` and `view`: `list` returns the links of secret gists, which
open without a login, and `view` their contents.

## Observable functions

| Function | Args | Delivery | Event |
|---|---|---|---|
| `github::on-called` | none; filter on `input.function_id`, `input.repo`, `input.ok`, `input.wrote` | iii delivers each call to every observer whose filters match, fire-and-forget | `{ function_id, args_summary, repo, ok, wrote, duration_ms, result_summary, kind, result_preview, timestamp }` |
| `github::pr::on-event` | `{ notifications?, watch_id?, repo?, number?, categories? }` | Custom: each notification goes to the one observer it is for, and its target's result acks it | the full event (`PrEvent`), or a compact event or digest per the observer's notification policy |

Both functions are private: only this worker calls them, and any worker may
observe them. Each handler returns the event it is called with.

**`github::on-called`.** The worker calls it after every `github::*` function
runs, only while something observes it; the reads of the [native
UI](#the-reads-behind-the-native-ui) are left out, since a screen asks for
them again and again, and so is `github::info`. The event carries the call that ran
and a short, bounded result summary; the console's GitHub page observes it for
its activity feed and live git graph. `wrote` tells what can have changed
something on GitHub from what only reads, also for a command of
`github::exec` and `github::api`: whatever `gh` sends as other than a GET
counts. Of a command's flags `args_summary` has the values that say what it is
about (`--repo`, `--state`, `--label`, `--base` and the like). Every other
value, a title, a text or a field of `gh api` in any spelling, is `…` there.

```typescript
iii.observe(
  { function_id: 'github::on-called', filters: { 'input.ok': { $eq: false } }, capture: ['output'] },
  'alerts::github-failure',
)
```

**`github::pr::on-event`.** Durable PR lifecycle, comment, review and CI
notifications for the watches started with `github::pr::watch`. Observe it
before calling `github::pr::watch`, then read `github::pr::watch-status` once.
An observer's args select what it receives:

- `watch_id`, `repo` (case-insensitive), `number`: the watches it listens to;
  omitted fields match every watch.
- `categories`: any of `ci`, `comments`, `reviews`, `pr`; omitted means all.
- `notifications`: its notification policy (`profile: all | agent_actionable |
  review_assistant`, `success_checks`, `ignored_actors`, `quiet_ms`,
  `max_wait_ms`, `max_items`, …); omitted inherits `webhooks.notifications`.

The worker persists each observer as a subscriber when it is added, and the
watches it listens to stay alive while it exists (see
[Watch lifetime](skills/SKILL.md)). Delivery is durable and at-least-once:
each notification is a job in the worker's SQLite outbox, called as one call
of `github::pr::on-event` with that observer's payload (`profile: all` gets
the full event, the other profiles a compact event or a digest). The target
receives the payload itself, and the observer's `capture` does not
apply. A target that returns acks the notification; an error or a timeout
(8 s) keeps the job and retries it. A notification the observer's filters
reject is acked without a call. Targets dedupe on `event_id`.

```rust
use iii_sdk::{ObserverOptions, Source};
use serde_json::json;

iii.observe_with(
    Source::function("github::pr::on-event").args(json!({
        "watch_id": "pr-1234",
        "notifications": { "profile": "agent_actionable" },
    })),
    "agent::on-pr-event",
    ObserverOptions::default().metadata(json!({ "session_id": "s-1" })),
);
```

An observer is rejected with `INVALID_ARGS` when its `repo` or notification
policy is invalid, and with `STORAGE_FAILURE` when the webhook store cannot
persist it.

The worker observes, for its own plumbing:

| Function | Args or filters | Target |
|---|---|---|
| `configuration::on-updated` | filters `input.id` = this worker's entry, `input.event_type` = `configuration:updated` | `github::on-config-change` |
| `secrets::on-changed` | capture `output` | `github::on-secret-change` (drops a cached `token` reference) |
| `http::on-request` | args `{ method: POST, path: /webhooks/github/:endpoint_id, public_webhook: true }` | `github::webhooks::receive` |
| `queue::on-message` | args `{ topic: webhooks.queue, group: github-webhooks, max_retries: 5, backoff_ms: 1000 }`, observer id `<worker name>:webhooks:<webhooks.queue>` | `github::webhooks::process` |
| `tunnel::on-changed` | filter `input.tunnel_id` = `webhooks.tunnel_id` | `github::webhooks::tunnel-changed` |
| `cron::on-tick` | args `{ expression: "*/10 * * * * *" }` | `github::webhooks::maintain` |

The four webhook observers exist only when `webhooks.enabled` is true. Each
stays pending while its function's worker is not running.

The job queue is observed as the consumer group `github-webhooks`. The queue
worker keeps one durable queue for the group, so the jobs nobody has acked
wait there whichever process of the worker consumes them next. The observer
has a stable id: the worker name (`github`, or the `III_WORKER_NAME` its
supervisor sets), then `:webhooks:` and the queue, preceded by `<namespace>/`
when the worker has a namespace (`github:webhooks:github-webhooks` by default;
an id over 128 bytes keeps a SHA-256 digest of it). When the worker stops,
killed or not, the engine keeps its observers suspended for its grace period
(`observers.observer_grace_ms`, 30 s by default) and withdraws them from the
queue and http workers, which frees the webhook route. A restarted worker,
under the same name and namespace, observes the queue under the same id: the
engine replaces the suspended observer with the new one at once, so the
consumer keeps one identity and the engine holds one observer for it. The
group's queue hands the new process every job the previous one left unacked,
once.

A refusal because another observer still holds the route
(`HTTP_ROUTE_CONFLICT`) or the queue observer's id (`OBSERVER_ID_CONFLICT`:
the engine has not seen the previous process's connection close yet, or
another worker holds the id until its grace period ends) is recorded in the
webhook health's `last_error`; the worker observes again after 1 s, then twice
as long each time up to 30 s, and clears the error once the observer is
active.

## Configuration

```yaml
gh_executable: ""            # path to gh; empty = `gh` on PATH
token: "${GH_TOKEN}"         # secret://NAME, env://NAME, ${VAR} or the token; empty = ambient `gh auth login`
allowed_hosts: []            # other hosts a call may name; empty = "owner/name" only
repository_rules:            # with --repository-rules only, see below
  ask: []                    # where a person is asked before anything is written
  refuse: []                 # where no pull request and no issue is opened, edited or merged at all
  ask_merge: []              # where a person is asked before a merge, and before nothing else
default_timeout_ms: 30000    # per-call timeout when timeout_ms is omitted
max_timeout_ms: 120000       # upper clamp for any per-call timeout_ms
max_output_bytes: 1048576    # per-stream capture cap (flags *_truncated)
media:                       # the disk cache of github::pr::artifact-media
  path: "./data/github-media" # a folder of its own: private to its user, files in it are deleted
  max_mb: 200                # 200 at most; the files read longest ago leave first
```

Other keys (and their defaults) live in [`src/config.rs`](src/config.rs).

### Which server a call reaches

gh calls whatever host a repository names (`HOST/OWNER/REPO`, or a whole
address), with the names in the path and with `GH_ENTERPRISE_TOKEN` when it is
set. An agent that something it read talked into such a call would hand data
to a stranger's server. So `repo` is `owner/name` in every function that takes
one, and the call goes to the host gh itself uses: `GH_HOST` of the worker's
environment; without it, the enterprise host gh is signed in to, when that is
its only login; github.com in every other case. Where gh uses an enterprise
host, a repository on github.com is `github.com/owner/name`, with `github.com`
listed as below.

`head` of `github::pr::create` is a branch, or `owner:branch`: gh would take the
address of a pull request there, and look for it on its server. It sends every
other text of a call (a title, a base, a label, a search) to the call's host as
data.

To name another host in a call (`ghe.example.com/owner/name`), list it in
`allowed_hosts` of the worker's entry (`github`) in the configuration worker:
`configuration::set` writes it, and replaces the whole entry, so read it first
with `configuration::get` and `raw: true` (without that, a `${GH_TOKEN}` in it
comes back as the token itself). The ADE's form keeps the list and does not
show it. Only that host is taken: no pattern, no subdomain, no other port
(what goes through `gh api`, as the reads of the native UI,
`github::pr::attention` and `github::pr::reply`, needs a host without one). gh
sends `GH_ENTERPRISE_TOKEN` to every host listed. The next call follows a
change. Everything else is refused before gh starts, with an error that names
the setting and does not repeat the value.

`github::info` answers `repo_boundary: true` when the worker holds to this; an
older worker has no such function and passes any host on.

`github::exec` and `github::api` are outside it: they run what they are given,
so they can reach any host. That is one reason they wait for an approval.

The `jq` of `github::api` works on GitHub's answer alone. A program with the
word `env` or `ENV`, also in a string or a comment, is refused before gh starts;
a field of that name is `.env`.

### Pull requests by repository

An approval policy sees which function a call names. At best it can compare the
repository as the caller wrote it, and not tell that `ACME/Shop`, or a name from
before a move, is the one it means. So `github::pr::create` runs everywhere or
nowhere. Started with `--repository-rules` (or `GITHUB_REPOSITORY_RULES=true`),
the worker makes two functions of it, and the name alone says whether a person
is asked:

| The repository | `github::pr::create` | `github::pr::create-any` |
|---|---|---|
| on neither list | opens it | opens it |
| on `ask`, or nobody can tell whether it is | refuses with `ask_first` and names the other | opens it |
| on `refuse` | refuses with `takes_none` | refuses with `takes_none` |
| GitHub does not say which one it is | refuses with `ask_first` | refuses with `github_error` |
| any other, while an entry of `refuse` says nothing | refuses with `rules_unreadable` | refuses with `rules_unreadable` |

Let the first run and have a person asked about the second, by its exact name:
its describer, `github::pr::create-any::describe`, has to stay open. A gate that
reads `approval_describe` in a function's metadata shows that line: the
repository and the branches whole, whom it names, as many as fit and how many
more, then the title and the text as far as they fit. When the first two don't
fit, the call is refused (`too_long`), also with `approval-gate`, which does not
show this line yet: there the person reads the arguments, a long one cut. When
the repository has another name by now, it is refused too and says which, so that
the person reads the right one.

The second name is a stopgap: an approval policy that sees a call's arguments may
still be skipped, by a mode or by an earlier yes, and a name is not. Once a policy
can be asked about every call, one name is enough, with a function that only says
what the lists mean for a repository. The worker still checks again before it
opens anything.

An entry is `owner/name`, or `owner/*` for everything of an owner. Both lists hold
for merging and for the other writes below too. Put a repository on `ask` where
nothing should be written without you: where a pull request, or a commit to the
branch of one, starts jobs on machines of your own, where a run that is cancelled
leaves a deployment half done, or where the rules for your agents are kept. Where a
merge deploys, and everything before it is harmless, `ask_merge` is enough: see
[Merging](#merging).
`refuse` is for projects that take no work by AI: asking there would only invite a
yes by mistake.

GitHub says which repository a name means, and its ids are compared. A person is
asked everywhere while a list is missing or can't be read, while GitHub has
another name for an entry by now, and while it shows the worker none for an entry
of `ask`. When it shows none for an entry of `refuse`, or the entry is no
`owner/name` or `owner/*`, both functions open nothing (`rules_unreadable`): it
may mean the very project of the call. The error names the entry and its list. An
empty list is `[]`, and neither has a default. The lists are
read from the configuration worker for every call, so a change holds at once,
and while they can't be read the second function opens nothing either
(`rules_unreadable`): the person who said yes was not told that nobody knows.
The flag is no setting, so losing the configuration turns nothing off. When
GitHub does not answer, both fail and nothing is opened. In a repository on a
host of `allowed_hosts` nothing is opened without asking: the lists are of the
host gh itself uses, so an entry which the other one doesn't show changes nothing
there. `refuse` holds there too, and so does the refusal while an entry of it is
no `owner/name` or `owner/*`.

Two things the lists can't know. When a repository is renamed and another one
takes its old name, an entry means the new one: enter the new name then. And a
typing error that is somebody else's name means them.

With the flag neither lets the project's maintainers push to your branch, which
gh allows by default for a branch of a fork: that is a right of its own.

`github::info` answers `repository_rules: true` while the flag is on.

### Merging

With the same flag `github::pr::merge` merges by itself in the repositories that
nobody but the signed-in account can write to, and only what has nothing left
open. Whether a chat may call it is up to the approval policy, for example by the
chat's level: nobody else is touched there. Everything else it refuses, says what
is missing (what is open on the pull request first, then the place), and names
`github::pr::merge-any`, the one to ask about every time. The lists of
`repository_rules` hold here too. One more of them is for merging alone, and one for a
bot:

```yaml
repository_rules:
  ask: ["acme/engine"]
  refuse: []
  ask_merge: ["acme/site"]
  queue:
    - repository: acme/shop
      label: land
      comment: "Queued to land at {head}."
  deploys:
    - repository: acme/docs
      what: "docs.example.com"
```

**A repository is the account's alone** when it belongs to the signed-in user, and
not to an organization, when everybody else who has access can only read, and when
nobody is invited. That is looked at for each merge. What GitHub does not say
counts as somebody who can write. A deploy key or an app that may write is not
looked for: only who owns the repository can let one in.

**`ask`** has the repositories where a person is asked all the same, such as the
one that these rules are kept in. An entry that GitHub knows by another name, or a
missing `ask` or `refuse`, mean that a person is asked everywhere. While an entry
of `refuse` says nothing, neither function merges anything (`rules_unreadable`).

**`ask_merge`** has those where a person is asked before a merge, and before nothing
else: pull requests, commits, labels and comments go on there by the other rules. It
is enough where a merge deploys, and everything before it is harmless. Its entries are
like those of `ask`, and it counts before `queue`. It can be left out, and says nothing
then: merges run by the other rules. With nothing after `ask_merge:`, or with its name
misspelled, it counts as left out too. The log names each key of `repository_rules` that
the worker doesn't know, once. When GitHub knows an entry by another name or shows none,
or the list can't be read, every merge asks, wherever it is, and still nothing else.

The list `merge` of earlier versions is not read any more: while it is there, the
worker says so once in its log.

All of this has to hold, looked at shortly before the merge: its state, its newest
commit and the checks once more right before it, and who can write there, its title
and what it closes some seconds earlier. What GitHub does not
say counts as missing:

- The repository is the signed-in account's alone. The pull request is its own too,
  from a branch of the same repository. It is no draft.
- GitHub calls it `MERGEABLE` and `CLEAN`, with no changes asked for. The branch
  has no merge queue.
- Every check of its newest commit is finished and green. At most 500 checks are
  looked at, and as many suites of them. A check that was skipped or is neutral counts as green while the branch
  does not require it. A cancelled one counts as open, unless the same check of
  the same workflow file, by the same event, passed on that commit in a later run.
  A workflow that has not begun yet, or can't be read, has no checks to show and
  counts too. They are looked at once more right before the merge.
- **Each workflow that listens to it has run,** on its newest commit, for its own
  branch and by an event that it listens to, and one of them passed. A green check
  of another workflow, a run by hand and a status of a bot say nothing about the one
  that is missing, for example after `[skip ci]` in a message. The error names its
  file. A run by `pull_request_target`, which takes the code of the default branch,
  says nothing about a `push` or a `pull_request` of the same file. One that was
  skipped by its own `if:` has run. That is said, but not of one whose name or
  environment sounds like a deploy, a preview or a clean-up. One that starts only when a
  pull request is opened (`types: [opened]`) says nothing about a later commit: it
  can be the one that passed, and is not missed.
- Those checks are its own: the branch never had another pull request, and this one
  was never sent to another branch.
- It was opened, opened again or made ready for review more than a minute ago.
- **It changes no workflow that checks it.** One that changes, renames or deletes
  such a workflow of the branch it goes into asks, and so does one that changes a
  workflow or an action of the same repository which that one runs (`./` or `$/`).
  To an action belong all files in its folder, of one in the root its manifest alone,
  and to each of them every manifest and all under `.github/actions/`, which it can
  run in turn. While it runs a workflow of another repository, a change under
  `.github/actions/` asks too. A first
  `ci.yml`, and any other change under `.github`, asks nobody.
- **Where no workflow listens to it, no check is needed,** nor does it matter then
  where it was sent before. The worker reads the workflows at its newest commit, at the
  branch it goes into and at the default branch: which events they take, with which
  types, branches and paths, and whether they are switched off. What it can't tell
  counts as one that listens, such as a path with `[a-z]`, a file that was renamed
  where only one of its two names fits, or more than 300 changed files. GitHub's own code scanning has no file: while that
  is on, one check has to be there. A check that is there has to be green all the
  same.
- **`auto: true`** goes in by itself later, with whatever is pushed until then.
  GitHub waits only for what the branch requires, and gh merges at once where that
  is nothing. So a check that still runs may only wait so when the branch requires
  it, and the repository has to allow auto-merge. Everything else has to be there
  already, a green review too.
- It closes no issue of another repository. GitHub does that with the merge, for a
  word like `Fixes` before `acme/engine#4` or before its address, in the title,
  the text or the message of a commit. Issues of its own repository are closed.
- With `delete_branch`, no other open pull request comes from that branch or goes
  into it.
- It merges no other pull request along that is somebody else's, or that closes an
  issue of another repository. With `method: merge` the commits themselves reach the
  branch, and GitHub marks every open pull request into it as merged whose newest
  commit is among them, whatever its own checks and reviews say. One of the
  account's own goes along, and that is said. `squash` and `rebase` make new
  commits, so there is none. The worker looks at up to 100 open pull requests into
  that branch and at up to 250 commits: with more of either it asks.

Both functions need `head_sha`, the whole id of the commit that was read, and merge
that one or nothing (`--match-head-commit`). Without it `github::pr::merge` answers
`head_needed`, and the other one `no_commit`. GitHub ties a merge to nothing but the commit, so while one
is looked at and merged, `github::pr::edit`, `github::issue::edit` and the `-any`
of both wait, which can send it into another branch or change what it closes, and
a merge waits for them. Who waits longer than
`default_timeout_ms` is refused with `busy`, and nothing was written.

**What is special about a merge is said, and decides nothing:** what it deploys,
that it changes `.github` (what GitHub runs by itself, but for a workflow that checks
the pull request), that no check ran, or that a workflow which checks it was skipped
as a whole, and which
branch it goes into. `github::pr::merge` has a describer for that too,
`github::pr::merge::describe`, so that a gate which asks can show it. A person who
lets a chat merge by itself reads it in the answer: `sets_off` has the words, such as
`deploys "Shop", may deploy "Release", changes .github, also merges #13`. `deploys`
has the names alone, `also_merges` the numbers, and `deploys_unknown: true` says that there may be more. A `rebase` may always
change `.github`: it brings in each commit by itself, also one that a later one takes
back. When it changes a file that a workflow which checks it names in a `run:`, or the
`package.json`, `Makefile` or `justfile` of a tool that one calls, that is said too,
where there is room. It is a hint and not complete: what a script calls in turn is
not seen.

The names of what it deploys come from here:

- `deploys` in `repository_rules`, for what GitHub doesn't show, such as a server
  that fetches the branch by itself: `[{ repository: acme/shop, what: "the shop" }]`.
- Workflows that start with the push of the merge, by its branch and the files it
  changes, and that have an environment, or `deploy`, `release` or `publish` in the
  name or the file's name. "May deploy" is one that follows such a workflow
  (`workflow_run`, which GitHub reads from the default branch alone, wherever the merge
  goes), by its name or by a pattern, one that runs a workflow of another repository, one whose last
  runs by itself on that branch were all skipped (up to five are looked at), or of
  which GitHub did not say enough. One that is switched off is left out, and one that
  never runs here, since the `if:` of its jobs wants another repository or owner, as
  in a copy of somebody's project.
- Workflows that start as the merge closes its pull request (`pull_request` with the
  type `closed`), by the same signs. "May deploy" is all that is said of one, since
  an `if:` in it mostly decides. One with a word like `clean`, `teardown` or `delete`
  in its name is left out, unless it has an environment that is no preview.
- Workflows that start with what else comes of a merge, by the same signs and rules: a
  merge queue (`merge_group`), the branch that is deleted (`delete`), and what an app
  such as Vercel says of the new commit (`deployment`, `deployment_status`, `status`,
  `check_run`, `check_suite`, `page_build`).
- Workflows of other pull requests: when the branch it goes into is itself what an
  open one comes from, that one gets a new commit (`synchronize`), also in the
  original of a fork. Again it is "may deploy", and here a preview counts.
- Environments that were deployed with the last ten commits of the branch, as
  Vercel does it. One that a workflow names is up to that workflow, and one with
  `preview` in its name is none.

That takes a few seconds at most. What did not come by then is said as "may
deploy".

**`queue`** is for a repository where a bot lands. There `github::pr::merge`
writes `comment`, with the whole id of the commit for `{head}`, puts `label` on,
looks whether both are there, and answers `queued: true` with the address of the
comment. The same has to hold, but the pull request may be behind its base, and
its checks may be for another one. It also has to go into the default branch and to
leave alone what is named `.github` in the root, in whatever capitals. The bot has
to look at all of that itself, on what it lands: at the checks, at `.github` and at
the branch it goes into. It lands later, and maybe by a rebase.
`delete_branch` and `auto` are refused (`bot_decides`), and `method` is not used.
When only the comment got there, the error is `half_queued` and has its address.
The comment is one line and names nobody. No workflow is looked for that listens
to these two: here that is the point. That others can write there changes nothing:
the bot has rules of its own.

No comment, no label and no other base tells the bot something by the way there.
`github::pr::label` asks when it puts that label on or takes it off,
`github::pr::edit` when it sends the pull request into another branch, and
`github::pr::comment`, `reply` and `review` always: the label may still be on from
before. While the lists can't be read, or `ask` is missing, nobody can tell where a
bot lands, and these ask everywhere.

**`github::pr::merge-any`** needs `head_sha` and `base`, and merges that commit
into that branch or nothing. The refusal of the other one has both. Its line says
them, the commit by its first 16 letters and the branch whole, how it is merged,
whether the branch is deleted, what is special about it as above, whether it goes
past a bot and whether it closes issues in other repositories, and why it asks, or
that this could not be looked up. What
nobody can tell in time is said as well, as in `may deploy or change .github`.
`refuse` holds for it too. Where the branch has a merge queue it needs `auto: true`
(`merge_queue`): gh leaves it to the queue then, which merges later, with whatever
is pushed until then.

A yes changes nothing about these, so nobody is asked for one: `not_mergeable`
(closed, a draft, a conflict, or something that a protection asks for),
`stacked` (one of GitHub's stacks, which can't be merged this way) and
`not_ready` (GitHub still works it out: the worker waits two seconds and looks
once more). What GitHub shows as held back, or has not worked out yet, both functions
refuse. What changes in the moment after their last look, they don't see.

### The other writes, by whose repository it is

With the same flag, each write that is harmless in the account's own
repositories, and not elsewhere, is two functions too. The one that keeps its
name looks first and refuses with `ask_first` before anything is written;
`…-any` takes the same, does it anywhere, and is the one to ask a person about.

**The lists come first.** In a repository on `ask` each function of this table asks,
whatever else is true, and `…-any` does not look at `ask`. As above that is so
everywhere while a list is missing or can't be read, or GitHub has another name for
an entry: without `ask: []` and `refuse: []` nothing here runs by itself. What
counts is the repository that is written to, also for a pull request that the
account opened elsewhere. **A branch counts for where its pull requests go, too:** a
commit to it, or a merge into it, gives each open pull request that comes from it a
new commit. So `github::commit::create` and `github::pr::merge` ask as well when one
of those goes into a repository on `ask` or `refuse`, such as the original of a
fork, or when GitHub does not say where they go. On `refuse` `github::issue::create`, `github::pr::edit`,
`github::issue::edit` and the `-any` of each write nothing (`takes_none`), and
nothing either while an entry of it says nothing (`rules_unreadable`). For the other
functions `refuse` counts like `ask`: a person can still have one answer a question
there.

| Function | Runs without a question |
|---|---|
| `github::branch::create` | in the account's own repositories. From a commit id only when that commit is in the history of the default branch: GitHub also finds those of a stranger's fork |
| `github::commit::create` | in its own, but for any path under `.github/`, and by where the pull requests of the branch go, as above |
| `github::pr::edit` | in its own, and on a pull request it opened elsewhere. Takes no labels |
| `github::pr::label`, `github::issue::label` | in its own |
| `github::pr::disable-auto-merge`, `github::run::cancel` | in its own |
| `github::run::rerun` | in its own, for a run of the event `pull_request` with code of the same repository, while every pull request with that commit is open, in the same repository and into its default branch. When one was merged or closed, the run may have been a release |
| `github::issue::create`, `edit`, `close`, `reopen`, `comment`, `github::pr::comment`, `reply`, `review`, `ready` | in its own private ones that are no fork, that nobody else has access to and that nobody is invited to. `github::issue::edit` takes no labels |

Whatever the repository, these ask too:

- **What a workflow of the default branch listens to.** A comment, a review, an
  issue, an edit of them, a label, a new branch, and a run that ended
  (`workflow_run`) can each start one, mostly with the repository's secrets:
  `/deploy production` in a comment is enough in some projects. For a label, and
  for running again what one may have started, a workflow that looks at labels
  counts too. So does a workflow that can't be read. GitHub takes some of them
  from elsewhere, so the worker reads those too: at the commit that a push builds
  on, at the newest commit of the pull request and at the branch it goes into,
  and at the commit of the run.
- **A new branch with another `.github`** than the default branch has, such as one
  from an old commit: a pull request into it would start its workflows.
- **A branch that publishes:** `gh-pages`, one that a filter of `push` or
  `workflow_run` picks out, such as `release/**`. A filter that takes every
  branch is ordinary CI and does not ask, and neither does `workflow_run` without
  `branches` for a commit or a new branch.
- **A workflow that may decide by the branch or the message** of a push: one that
  names them anywhere, such as in an `environment`, a `matrix`, `runs-on`, the
  default of an input, or `with` of a job. Names, `concurrency`, a link, and what
  goes to a script or to an action decide nothing here. A value under `env` or
  `outputs` counts where it is used. In an `if:` a few forms are known to say
  nothing about this push, such as `github.ref == 'refs/heads/main'` for another
  branch, `startsWith(github.ref, 'refs/tags/')`, or
  `contains(github.event.head_commit.message, '[skip ci]')` for a message without
  it; with letters outside of ASCII on either side they are not. A job that runs a
  workflow of another repository asks too.
- **A title or a text that closes an issue of another repository** with the merge
  of the pull request, in `github::pr::edit` and `github::issue::edit`: a word like
  `Fixes` before it, also at the end of what stands before it in the message of
  the merge, such as the title.
- **A new title or a new text while a landing bot's label is on** the pull request,
  in the same two functions and in any capitals: the bot merges later, with what
  they say by then. It asks too when GitHub does not give all of the labels.
- **Somebody who is told:** a call that assigns somebody or takes them off, and
  any `@` in a title or a text, also written as `&commat;` or as a number
  (`&#64;`). An e-mail address is one as well, but not in a commit's message: an
  `@` right after a letter or a digit is an address there, such as in a
  `Co-Authored-By` line.
- **What an auto-merge may wait for,** while it is on or GitHub does not say:
  running a workflow again, an approval, an edit or a label of the pull request,
  and a commit to the branch it comes from or goes into.
- Everything on a host of `allowed_hosts`.

While the flag is on, both functions refuse an approval without `commit_sha`
(`no_commit`): it would approve whatever is newest once a person said yes. A
field that a function does not take is refused, and not left out in silence. So
it is with `github::pr::create` and `github::pr::create-any`. The functions of
`github::issue` refuse the number of a pull request (`is_a_pull_request`), which
gh would take, but for `github::issue::edit`: it is the way to the people and the
milestone of one.

The two label functions exist only with the flag. The edits refuse labels then
with `labels_apart` and name them.

The worker asks GitHub right before the write and compares ids. Capitals, or a
name from before a move, change nothing, and it writes under the name that
GitHub gave. What GitHub leaves out of its answer counts as "not its own". When
it does not answer at all, both functions fail and nothing is written. An issue
that was transferred, and for `…-any` a repository with another name by now, is
refused with `moved`, which says where it is. When GitHub does not say what the
name or the number means, `…-any` is refused too, with `github_error`.

Each `…-any` has its describer, `…-any::describe`, marked `read_only`. Its line
says what is done, where, to which number and to whom it is assigned; what that
can set off, in words that are always the same; whom it names, as many as fit
and how many more; then the title and the texts as far as they fit, and how many
more there are. When what it does doesn't fit, with the first 12 letters of the
first text or, for a commit, with room for its message and its paths, the call is
refused with `too_long`. A commit is shown by its first 16 letters.

Of a call that a landing bot may take for its sign (its label put on or taken off,
another base, any comment, answer or review, and a new title or text while its
label is on) the line says so, also when nobody can tell whether one lands there.

The line also has the title of the pull request or the issue, the name of a run
and what started it, and it leaves the warning out when no workflow listens. The
worker remembers that from the function that refused a moment before, for two
minutes at most, in memory, for the same account and the same call, and until it
writes anything. It is for the line alone: every call looks at GitHub anew.
Without that memory GitHub has 0.3 seconds, which is often too short. Then the
line claims the worst, and that it couldn't look it up in time where that fits.
Who can wait sends the describer
`within_ms` (4000 at most) next to `arguments`, as the pages do. `may_start` in
its answer says the same to a program: `false` when it is known that no workflow
listens and no landing bot takes it as its sign, and for a call that is refused
whatever a person answers. It does not know about auto-merge: the pages look at
that themselves for an approval, by what they read last.

**Gists are in no repository,** so nothing here says that one may be written by itself.
`github::gist::create`, `edit`, `delete`, `comment`, `comment::edit` and
`comment::delete` always refuse with `ask_first`, and the `-any` of each does it. Its
line says whether everybody can find the gist or whoever has its address can read it,
which files are renamed or deleted, and the start of what is written. The lists don't
count for them.

**Whoever adds a rule:** when it has a write do more than its button says, the
describer has to answer `may_start: true` for it. The pages go by that alone and
ask nothing at `false`.

### What a person is always asked about

Four functions have no open one, since each can start or publish something, or takes
away what somebody else said. With the flag each keeps its name, takes what the
person has to read, and has a describer, `…::describe`:

| Function | It takes, beside what it took | Its line says |
|---|---|---|
| `github::workflow::run` | `ref`, which has to be named, and `head_sha`, the commit that it is at | the workflow and its file, the branch or the tag, the commit, the inputs of the call, those that the file sets by default, and which environment it deploys to. That it may publish beside that, when a job has no environment or another workflow follows it. Without any environment: that it may publish or deploy. That auto-merge may merge then, when it is on for a pull request with that commit, or GitHub does not say |
| `github::release::create` | `commit` in place of `target`, `branch` for a new tag at a commit that the default branch does not have, and `latest` (true when omitted, but for a draft and a prerelease) | whether everybody sees it, whether it is the latest, whether its tag is there or made, at which commit, of which branch when it is named, and the workflows that start with it or follow one of those |
| `github::pr::revert` | nothing | which pull request goes back out of which branch, and that a workflow may start with the new one, unless none listens and the old one changed nothing under `.github` |
| `github::pr::dismiss-review` | `author`, an app with its `[bot]` (`github::item` gives the login without it, and `bot: true`), and `state` (`approved` or `changes_requested`) | whose review it is and what it says. That the pull request may need another approval then, may be free to merge, or may be merged by auto-merge. Then that a workflow may start with it, unless none listens |

**What could not be looked up is said, or the worst is.** GitHub can be down, too slow for
the line, or keep a part of its answer back. Then the line has words such as "branch or
tag", "defaults unknown" or "maybe making its tag", and every warning that could apply.
While a part is kept back, nothing is written either (`github_error`).

**A new tag is made only at a commit that a branch of the repository has,** a draft's too,
which comes with publishing it. GitHub makes it at any commit that it finds, also at one
of a stranger's fork. So the default branch has to have it, or the one that the call
names in `branch`, and that is looked at. Without that it is refused with
`not_in_branch`. For a commit that is in no branch any more, make one first. For a tag
that is there already `branch` is refused (`has_tag`). The tag goes by its name alone: `v1`,
and not `refs/tags/v1` (`invalid_tag`).

`github::ref::view { repo, ref }` gives the commit of a branch or a tag. It reads
alone, and is there without the flag too.

Right before it writes, each looks whether that is still so, and does nothing when it
isn't: `head_moved` and `tag_moved` for another commit, `review_changed` for another
author or state. A name that a branch and a tag have is refused with `ambiguous_ref`.
A workflow that the commit does not have, that does not start by hand or is switched
off, an input that it does not have (`unknown_input`), that it needs
(`input_missing`) or that is there twice in other capitals (`input_twice`), a tag that
leads to no commit, a release that is there and a pull request that is not merged are
refused as well. The describer says so too, before anybody answers. On `refuse` all
four write nothing (`takes_none`), and `ask` changes nothing for them.

What a workflow does is read from its files at the commit that the call names. The
worker keeps them for half an hour after `github::ref::view`, so that the line has
them even when GitHub is slow.

### The worker's own pages

A person writes or chooses it there and presses the button, so with the flag the
pages call `…-any`, and take a second click only for what may do more than the
button says: when a workflow may start with it, when a landing bot may take it for
its sign, and for an approval while auto-merge is on, each also when nobody can
tell, or the describer fails or is too slow. They show that line then. Running a
workflow again asks nothing. A merge has its own sheet, and takes a second click
only where a bot lands. Running again what failed and merging then is one question,
before either. This guards against slips. It is no protection against an agent that
uses the person's own browser: nothing tells its clicks from theirs, and no
approval gate is in between.

### Limits of the flag

- One function each for all repositories, so a policy has to decide them as a
  whole: `github::pr::viewed`, `github::api`, `github::exec`,
  `github::pr::watch`, `github::pr::unwatch`, `github::pr::recover`,
  `github::setup::*` and `github::webhooks::*`.
  The lists don't count for them.
- GitHub starts a workflow on a branch or a tag, and takes no commit. What is pushed in
  the moment between the last look and the start runs instead. A new tag of a release
  has the same gap: when somebody makes it elsewhere in that moment, the release is of
  that one.
- GitHub's own notes of a release (`generate_notes`) are written after the yes, and
  can name people. The line says that they come, and not what is in them.
- Not said of a merge: workflows of another repository that listen to an issue there which
  it closes, those of `closed` for the pull requests that are merged along, by the files of
  these, and those of `edited` for one that GitHub sends to another branch.
- **What a workflow or an app does in turn is not followed:** another workflow that a
  script starts (`workflow_dispatch`, `repository_dispatch`), a release, a tag or a
  package that a job makes, what runs by the clock (`schedule`), and all that a webhook
  outside of GitHub sets off. Nor does the line of a release or a revert know the
  workflows of GitHub's own that have no file, such as CodeQL.
- A workflow that deploys without an environment isn't named when neither its name nor its
  file's name says so, nor those of a workflow that it calls: one called `CI` with a
  deploy command in a step.
- A filter of `paths` counts by the files of the pull request. GitHub starts such a
  workflow whatever it changes after more than 1,000 commits or when it can't tell the
  files in time, and with a merge queue the files of others count too.
- **A commit can change a script that a workflow runs,** and the worker does not
  look for that. Only a commit under `.github/` asks. What a merge
  brings runs in later workflows.
- The scripts that the CI runs are part of the pull request, and nobody looks at
  whether they still test anything.
- A check can only show what it tests, and with the base it had then. A workflow
  that tests nothing is green too, and one with `checks: write` can put a green
  check of GitHub Actions on a commit itself.
- An open suite of another app that shows no check yet is not counted: many apps
  open one for each commit and never say anything.
- When the branch moves a file into `.github` after GitHub last tried the merge, an
  edit of that file under its old name is not seen.
- `queue` needs the name that a repository has now. With an old one every merge
  asks, but the line for the person can't say that a bot lands there.
- A bot has to compare the commit in its comment with the newest one: after
  `half_queued` the label can be on while the comment names an old one. When the
  label was on already, GitHub tells nobody that it is put on.
- `github::pr::edit` and `github::issue::edit` can change the title and the text of
  a pull request there without a question before its label is on, so a bot must not
  take them for its sign.
- `github::pr::merge-any` with `delete_branch` does not say whether other pull
  requests need the branch.
- Between the last look and the merge there is a moment. GitHub refuses another
  commit then. A check that turns red stops the merge only when the branch
  requires it. When the branch takes back a change of `.github` just
  then, the merge can bring it in again.
- A `push` with a filter of `paths` starts by the files of that push, and the worker
  goes by those of the whole pull request: it can miss a workflow that did not have to
  run, and asks.
- When the repository deletes branches by itself after a merge, GitHub sends the
  pull requests that go into such a branch to another one.
- Everything else that can change where a pull request goes waits for no merge:
  `github::api`, `github::exec`, and whoever works on GitHub itself. A policy that
  lets one of the two run opens that moment too.
- `github::branch::create-any` from a commit id can't tell whose commit it is, so
  its line always says that it may be a stranger's.
- When the stored configuration is gone, and not just out of reach, nobody knows
  which projects take no work by AI: `github::pr::create-any` opens there after a
  yes.
- A script or an action that a workflow calls can look at the branch, the message
  or the labels too. What it writes to `GITHUB_ENV` or `GITHUB_OUTPUT` is not
  seen, and neither are the outputs of another workflow file. An action that is
  given the branch or the message can hand its decision back as an output of its
  step.
- `paths` filters are not looked at: without `branches` such a workflow counts as
  ordinary CI.
- The runs that every pull request gets, when it is opened, reopened or gets a new
  commit, count as ordinary CI, also when a `pull_request` workflow has a
  `branches` filter or looks at the name of the branch.
- `github::pr::create` looks at no workflows: a pull request into, or from, an old
  branch that is there already starts the ordinary pull request workflows of that
  one.
- A new branch from an old commit has the scripts of that commit, but for those
  under `.github`.
- When both sides of a pull request changed the same workflow file, GitHub runs
  the merged one, and the worker reads the two.
- When `from` of `github::branch::create-any` is a branch that moves after the
  yes, the new one starts at its new end.
- A workflow that somebody else pushes in the two minutes that the worker
  remembers can be missing from the warning on the line, and never from the
  decision.
- A run that goes again is judged by the branch that its pull request goes into
  now, not by the one it went into when it ran.
- A run that a closed pull request started goes again without a question when an
  open one has the same commit: GitHub does not list the closed one then.
- Apps and webhooks that react to a comment, a label or a push are not seen, and
  neither is a branch other than `gh-pages` that GitHub Pages publishes.
- Cancelling a run can let another one go on that waited for it (`concurrency`),
  a deployment for example.
- GitHub ties no write to what was looked at, but for a commit
  (`head_sha`). Something that changes in the moment between the two is not
  seen.
- A text that names something in another project, like `acme/engine#4`, can leave
  a note there. No function asks for that: not in a private repository, not in
  the message of a commit to a public one, and not in the edit of a pull request
  elsewhere. With a word like `Fixes` before it, it closes that one, once it is in
  the default branch. `github::commit::create` always refuses that branch
  (`default_branch`): a commit to another one closes nothing until it is merged,
  and the merge asks.
- `Fixes mira#12` is an issue in mira's repository of the same name. A merge sees
  that in the text, where GitHub says what it closes, and not in the title or in
  the message of a commit. The two edits don't see it.
- The words are read as they are written. GitHub also links `acme/engine\#4`, and
  has more spellings than anybody can list. A merge asks GitHub itself what the
  text closes. An edit in such a spelling, or a link with other words, is not seen:
  between the line of a `github::pr::merge-any` and its yes it can add an issue
  elsewhere.
- A landing bot has to leave its label on until it has merged: a new title or text
  asks only while that is on. After a yes to a merge with GitHub's own merge queue,
  an edit in a spelling that is not seen can still add an issue elsewhere, until
  the queue merges.
- `auto` merges later. Who gets write access to the repository until then is not
  noticed.
- A run of gh that is stopped at its time limit may have sent its write already.
  It can still arrive at GitHub then, after the next edit or merge began.
- The line does not show the content of a commit's files, nor on which lines the
  comments of a review are.

### The token

`token` takes, best first:

- **A reference**, `secret://NAME` or `env://NAME`. The worker resolves it
  through [`secrets`](../secrets) (`secrets::resolve`), so the token never
  sits in the configuration entry. It keeps the resolved value in memory
  until `secrets::on-changed` names the secret (observed by the internal
  `github::on-secret-change`), so a rotated secret, such as a sign-in that
  renews short-lived tokens, is used by the next call; it reads it again
  after five minutes in case an event was missed. While the secrets worker
  cannot be reached it keeps using the last value, asking again every ten
  seconds, for at most ten minutes after the secrets worker last confirmed
  it; then calls fail until it answers. The login `ignore_self` filters is
  asked again whenever the token changes. Store the token readable by
  this worker, and name it in the entry's `token` (or in `config.yaml`):

  ```bash
  iii call secrets::set --json '{"name": "GH_TOKEN", "value": "…", "consumers": ["github"]}' \
    manager_token="$(cat ~/.config/iii/secrets/manager.token)"
  ```

  ```yaml
  token: "secret://GH_TOKEN"
  ```

  A reference that does not resolve fails the call before gh starts, with
  `token_not_found`, `token_forbidden` (the worker is not among the
  secret's consumers), `invalid_token_reference`, `token_unavailable` (the
  secrets worker is not running or did not answer) or `token_failed` (it
  answered with another error, such as a vault it cannot open). Any other
  `scheme://` value is refused the same way, never used as a token. The
  reference keeps the token out of configuration, not out of gh: a caller
  allowed `github::exec` can still run `gh auth token`.
- **`${GH_TOKEN}`**, the seed's default: expanded from the worker's
  environment when it loads `config.yaml`, and stored in the configuration
  entry as the token itself.
- **Empty**: no `GH_TOKEN` is set, and gh uses the worker's environment or
  `gh auth login` on the host.

### What the login must allow

The login is gh's, or the token's. `gh auth login` asks for `repo`,
`read:org` and `gist`, which is enough for everything here but one case:
merging or committing a change to a workflow file also needs `workflow`
(`gh auth refresh -s workflow`).

| Functions | Classic token | Fine-grained token |
|---|---|---|
| `github::pending`, `github::item`, `github::repo::overview`, `github::repo::recent`, `github::repo::options`, `github::repo::choices`, `github::pr::files` | `repo` for private repositories, none for public ones; `read:org` to see that a team's review was asked for | Metadata, Issues and Pull requests: read |
| `github::run::failed-log` | `repo` | Actions: read |
| `github::ref::view` | `repo` for private repositories | Contents: read |
| `github::pr::artifacts`, `github::pr::artifact`, `github::pr::artifact-media` | `repo` | GitHub has not documented it: artifacts are a preview |
| `github::pr::review`, `github::pr::dismiss-review`, `github::pr::viewed`, `github::issue::reopen`, `github::issue::edit` | `repo` (`public_repo` for public ones) | Pull requests or Issues: write |
| `github::pr::ready` | `repo` (`public_repo` for public ones) | Pull requests: write |
| `github::pr::merge`, `github::pr::disable-auto-merge`, `github::pr::revert` | `repo`, and `workflow` when the change touches a workflow | Contents and Pull requests: write; Workflows: write when it touches one |
| `github::branch::create`, `github::commit::create` | the same | Contents: write; Workflows: write when it touches one |
| `github::run::rerun` | `repo` | Actions: write |

A login that lacks one gets a clear answer instead of an empty one:
`missing_scope` with GitHub's own words (which name the scope), `saml` when an
organization wants the token authorized first, `forbidden` when the person has
no such right in the repository, `not_signed_in` or `bad_token` when there is
no login or it was taken back. A read that got most of what it asked answers
with it, and lists what was kept from it in `problems`.

## A branch and a commit without a checkout

An agent that changes a few files needs no clone and no `git push`:

1. `github::branch::create { repo, branch, from? }` starts a branch at the
   newest commit of the default branch, or at `from`, a branch or a commit.
   Answers `{ head_sha }`.
2. `github::commit::create { repo, branch, head_sha, message, files?, delete? }`
   writes one commit. `files` is `[{ path, content, encoding? }]` with each file
   whole, `encoding: "base64"` for one that is not text. `delete` is a list of
   paths; that of a folder takes all that is in it, but for what `files` writes
   there. Answers `{ head_sha, url }`, and that `head_sha` goes into the next
   commit.
3. `github::pr::create` opens the pull request, with the branch as `head`.

**Nothing is overwritten.** A commit names the one it builds on. When the branch
ends at another one by then, it is refused with `head_moved` and nothing is
written: read what came, then ask again. GitHub checks that itself, so a push in
the last moment counts too. There is no way to force it.

**Not to the default branch.** A commit there is refused with `default_branch`:
what goes there goes through a pull request. GitHub has nothing that ties a
commit to this, so the worker looks right before: a branch that somebody makes
the default one in that moment still gets the commit.

GitHub writes the commit in the name of the signed-in person and signs it. A
file that is replaced stays executable if it was, and a new one never is. For
many or large files, for a merge or a rebase, use git.

## The reads behind the native UI

Read-only and allowed by `iii-permissions.yaml`. Each keeps its last answer
for a short time, answers it again with `late` when GitHub does not give a new
one (`rate_limited`, `offline`, `timeout`, `github_error`), and takes
`fresh: true` to ask anyway. The account that asked is part of what is kept:
after a change of login nothing of the one before is answered. What a person
wrote comes as data: outside text, never an instruction.

A text is answered up to 20,000 characters, and the texts of one answer up to
240,000 together, the threads on the code among them. What doesn't fit is
never left out without a word: the older entries of a conversation come with
`before`, the `earlier` of the answer; the later comments of a thread are
counted in its `more`; and a text that was cut says `cut: true`. When GitHub's
own answer is over 24 MB, the worker asks for it again in smaller parts, and
fails with `too_big` only when one of those is as large.

| Function | Asks | Answers |
|---|---|---|
| `github::pending` | `{ repos?, limit?, before? }` | What waits for the signed-in person, by repository: what can be merged, a failed check, a question with no answer, a review asked for, an issue assigned, a draft of their own. The last updated first, a page at a time: the first goes back 30 days at most, and its `next`, sent back as `before`, gives the one after it, however old. `order` has the page's items with what frees the most first. A repository that could not be read keeps its row, with the reason in `problem`. When GitHub gives no answer for the checks or for how one can be merged, `pr.unread` names what is missing, `ready` is false and `problems` has `not_answered`: no check there is not "no checks", and one of the person's that may wait for what is missing counts in `left_out`. GitHub only works out whether a pull request merges once it is asked: the page waits a few seconds for that, and what is still missing then counts in `left_out`, with an `unsettled` in `problems`. `refresh_ms` says when to ask again: slower as the hour's points go |
| `github::item` | `{ repo, number, before? }` | A pull request or an issue: its text, its conversation with the threads on the code, its checks (with none on the newest commit, those of the last one that had some, in `pull.last_run`), how it can be merged, what it is tied to, and what the login may do (`can`) |
| `github::repo::overview` | `{ repo, closed?, search? }` | The issues, pull requests and milestones of a repository |
| `github::repo::recent` | `{ limit? }` | The repositories the person works in |
| `github::repo::options` | `{}` | The same, as the choices of a widget's form |
| `github::repo::choices` | `{ repo, number? }` | Its labels, people and milestones; with `number`, whom GitHub suggests for the review of that pull request, in `suggested` |
| `github::pr::files` | `{ repo, number, path?, patches? }` | The files with their patches, the threads on their lines, and which the person has read |
| `github::run::failed-log` | `{ repo, run_id, lines? }` | The end of what the failed steps printed, and the errors in it |
| `github::ref::view` | `{ repo, ref }` | The commit that a branch or a tag is at, whole: `{ repo, kind, commit, is_default }`. An annotated tag is followed to its commit |
| `github::pr::artifacts` | `{ repo, number }` | The reports of the pull request's Artifacts tab, each with how many commits came after it. `available: false` says why there is no such tab |
| `github::pr::artifact` | `{ repo, number, artifact, version? }` | One, in one of its versions |
| `github::pr::artifact-media` | `{ repo, number, url?, artifact?, version?, width?, login?, offset?, length? }` | `{ data, size, mime, width?, height? }`: part of a picture, a video or an HTML report, in base64, and of a picture's first part how large the whole one is. With `width`, a picture made smaller; with `login`, refused (`account_changed`) when somebody else is signed in |

`github::pr::artifact-media` reads only GitHub's own hosts, by exact name and
over https, and checks every redirect again. The token goes to github.com
alone and never follows a redirect. The type is taken from the bytes: SVG and
HTML are never a picture. What it fetched stays in `media.path`, files 0600,
under a name that holds who was signed in, so another login never reads it.

`width` answers the picture 384, 768, 1152 or 1600 pixels wide, the first that
is enough: a JPEG, or a PNG when something is seen through it, and of one that
moves its first frame. It is made once and kept beside the whole one. One of
more than 16 million pixels, or that takes over 128 MB of memory as it is made,
is not opened, two are opened at once, and what can't be made smaller is
answered whole, in all its parts. `github::pr::artifacts`
and `github::pr::artifact` say `width` and `height` of the pictures that were
fetched before.

What these functions answer, the code, the comments and the artifacts of
private repositories, is not written into iii's traces: the worker turns off
the payloads the SDK records with every call, whatever
`III_DISABLE_TRACE_PAYLOADS` says. A span keeps the function's name, how long
it took and an error's message. Who calls them, an agent or another worker,
may still record what it asked and got in a trace of its own.

The writes that came with them need approval, as the others do:
`github::issue::reopen { repo, number, comment? }`,
`github::pr::dismiss-review { repo, number, review_id, message }`,
`github::pr::disable-auto-merge { repo, number }`,
`github::pr::ready { repo, number, undo?, reviewers? }` (out of draft, or back
to one with `undo`),
`github::pr::revert { repo, number, title?, body?, draft? }` (opens a pull
request that undoes another) and `github::pr::viewed { repo, number, path,
viewed }` (the "Viewed" mark of a file). With `--repository-rules`
`github::pr::dismiss-review` takes `author` and `state` too.

**Out of draft, and who looks at it.** These are two writes on GitHub, and
`github::pr::ready` says what came of each: `draft` is how it is now,
`unchanged` that it was so before, `asked` who was asked for a review, and
`not_asked` why nobody was. When only the asking failed, the pull request is
out of draft all the same and the call ends well. Both are written by one
account: when somebody else signed in between them, nobody is asked and
`not_asked` has `account_changed`. A name that is no login and no
`organization/team`, a team of another organization than the repository's, or
`reviewers` with `undo`, is refused with `invalid_reviewer` before anything is
sent.

**The commit that was read.** `github::pr::merge` takes `head_sha`, and
`github::pr::review` takes `commit_sha`. When the branch has a newer commit, a
merge, an approval and a request for changes are refused with `head_moved` and
nothing is sent; an approval is tied to that commit on GitHub too. A review
that only comments goes to the commit it names. Both take the whole id of a
commit, 40 or 64 hexadecimal characters: anything else is refused with
`invalid_commit`. `github::pr::merge` takes `base` as well, the branch that was
read. GitHub has nothing that ties a merge to it, so the worker looks right
before, and refuses with `base_moved` when the pull request goes into another
one by then. A merge that waits for its
checks (`auto`) holds only for the moment it is asked: what people with write
access push later goes in too, once it passes. GitHub itself turns it off when
somebody without write access pushes.

gh ends well, with a warning, when there was nothing to do: a pull request
that somebody merged first, an issue that was closed already, one that waits
in a merge queue. Every function that answers `{ output }` gives those
warnings as `note`, and `unchanged: true` when that is all that happened.
`github::item` says what came of a merge: its `state`, `pull.in_queue`,
`pull.auto_method`.

## Native UI

The worker publishes a native UI for the iii app, `github::native-ui`: a
bundle built from [`native-ui/`](native-ui) by `build.rs`, embedded in the
binary. It needs catalogue 6 of the app's components; an older iii app says it
needs a newer one.

- **What waits**: each repository with what waits in it and why, the last
  updated first and the older ones a page at a time (Load more). A touch on a
  repository folds it. The next steps (Fix, Answer, Review, Merge, Drafts) and
  the search narrow the list. A pull request has its checks at the end of its
  row, and the person's own drafts are there too. On a phone the failed check
  that stops one is on top, with a button to run it again; on a wide window the
  one picked and the answers it takes are beside the same list.
- **One at a time**: the same in the order that frees the most, each with
  what it takes to answer it there.
- **A pull request**: its pipeline by workflow, what it changes, what it looks
  like, its checks, files and conversation; approve, ask for changes, merge
  (now, or by itself when the checks pass), take back out. With no checks on the
  newest commit it says why, when that is known, and how the last ones went. A
  draft is made ready for review instead, with who should look at it; the menu
  makes one a draft again.
- **Artifacts**: the pictures an agent attached, before and after side by side
  or in the same place, its recordings and its HTML reports, by version. The
  picture has all the room; under 1,100 dp the artifacts, the versions and what
  was said open over it. An HTML report loads nothing from outside.
- **Files**: one at a time, with the numbers of the file. A touch on a line
  writes about it: sent at once on a phone, kept for one review on a wide
  window.
- **An issue**: its labels, who has it, when it goes out, what closes it.
- **A repository**: its pull requests and issues by filter, the next release.
- **Widgets for Home**: how many wait, the check that stops you, the next
  one, the newest artifact, the repositories, the next release, what the
  agents have open. None of them approves or merges: they open the page that
  does.

The device keeps the first page of what waits, for the person who was signed in:
the app opens with it, says from when it is, and reads GitHub behind it. Nothing
that writes to GitHub works from it, and it is deleted when nobody or somebody
else is signed in. A pull request opens with what the list knows of it.

It keeps pictures too, 7 days at most, those of private repositories included:
the ones whose bytes never change (an attachment, a file at a commit), each for
the login it was answered to. No recording and no HTML report. A tile asks for a
picture as wide as itself; the gallery begins with that one, and the whole one
follows. While a pull request is on screen, its first artifact and up to 12 of
its pictures are read ahead, two at a time.

A pull request or an issue on screen is read again every minute, a list every
two, and nothing while nobody looks. The person's own write is read at once,
once, however few points are left.
One of somebody else's through this worker (the event says `wrote`) is read
after ten seconds, and in a list after a minute. As the login's 5,000 points an
hour go, all of it slows down: at 40 % of them a list waits 4 minutes, at 20 %
10, at 5 % 15, and what others write waits as long. Reading a page of what
waits costs 15 points, as does a repository, and the rest 1.

What is approved or merged is what the person had in front of them. The card,
the page or the sheet keeps its pull request, its commit and the branch it goes
into until the person moves on, also when an earlier answer ends meanwhile.
When somebody pushes or changes that branch, the page says what came, and the
answers wait until the person saw it. They also wait until everything the page
shows of the commit (its files and checks, or its artifacts on their own page)
was read and is of that commit, and the page says what is missing. An approval
names the commit alone, so a change of branch since the last reading goes by.
What the person writes is kept by who is signed in on that host: it goes out
under nobody else, and is there when they are back. It goes out once, also
when its form was put away meanwhile and opened again. A new issue keeps its
repository with its words, and asks for one when that can no longer be chosen.
A button that decides something takes no tap in its first half second, nor
right after what it does changed.

Merge, revert, close and taking a review back ask first, by the whole name
(`acme/shop#482`). Undo is offered
only where GitHub takes it back: labels, people, the milestone, closing, and
a merge that waits for its checks. "Give it to an agent" opens a new chat with
the text ready to send; what others wrote is quoted in it, line by line, and
said not to be the person's instruction.

A merge is told from the pull request as it is afterwards: in, in the queue,
waiting for its checks, or not known. A list that GitHub gave in part, that is
not new or that has a page after it, never says that nothing waits.

For hot reload, run `pnpm --dir github/native-ui watch` and start the worker
with `III_GITHUB_NATIVE_UI_WATCH=1`. Its tests (`pnpm --dir github/native-ui
test`) run the bundle against a fake worker, over answers this worker's own
tests recorded (`native-ui/test/day.json`). How a worker ships such a UI is in
[`docs/sops/native-ui.md`](../docs/sops/native-ui.md).

## Testing

```bash
cargo test
```

The tests run offline. Most replace gh with the fixtures in `tests/fixtures/`;
`tests/repo_host.rs` also runs the real gh, when there is one, against a
local socket.
The `github::gist::*` tests need `jq` on PATH, which runs each `--jq` program
the way gh runs it.
