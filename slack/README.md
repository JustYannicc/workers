# slack

Slack as an iii worker. Two surfaces in one worker:

1. **Slack Web API** as `slack::*` functions — agent-callable and
   console-callable, so anything you can do through the Slack API you can do
   through this worker. Needs a bot token or a user token; plain outbound
   HTTPS, no ingress.
2. **Harness bridge** — @mention the bot in Slack and it runs a `harness::send`
   turn, streaming the reply back into the thread using Slack's native streaming
   (`chat.startStream`/`appendStream`/`stopStream`), with inline Block Kit
   approvals. The bridge is additive: it activates only when a bot token and a
   public engine URL + signing secret (or an app token) are configured and the
   harness stack is connected.

## Install

```bash
# API surface only:
iii call compose::add worker=slack
# For the bridge, also install the harness stack and console:
iii call compose::add worker=harness worker=ade
```

## Configure

Set a bot token, a user token, or both in the console
**Configuration → Workers → slack**, export `SLACK_BOT_TOKEN` and/or
`SLACK_USER_TOKEN` (and optionally `SLACK_APP_TOKEN`, `SLACK_SIGNING_SECRET`) in
the worker's environment, or seed them from a config file:

```yaml
bot_token: "${SLACK_BOT_TOKEN}"   # xoxb-; required unless user_token is set
user_token: "${SLACK_USER_TOKEN}" # xoxp-; required unless bot_token is set
timeout_ms: 10000
max_download_bytes: 10485760      # slack::files::download size limit (10 MiB; at most 32 MiB)
```

### Acting as a person

Every typed function takes `use_user_token` (default `false`) and `workspace`
(see below). With `use_user_token: true` the call is sent with the user token, so
Slack sees the person who authorized it, not the bot: a message is posted under
their name, a list shows the conversations they are in. `use_user_token` itself
is never sent to Slack. Slack's own `as_user` parameter (on `chat.postMessage`,
`chat.update`, `chat.delete` and the like) is a method parameter and passes
through unchanged. `slack::call` chooses the token with its `as_user` field,
since its Slack parameters sit in `params`. `slack::search::messages` always
uses the user token and takes no `use_user_token`, only `workspace`.

For people who use Slack through agents as themselves, the worker can run on a
user token alone: leave `bot_token` empty and every call uses the user token.
The bridge acts as the bot, so without a bot token: the HTTP routes and Socket
Mode are not started (the worker logs why at boot and on every reload, and
`slack::config-status` reports it as `bridge_disabled_reason`); the session,
harness and approval observers still receive events but return at once, with
one debug line each; and `slack::notify` fails with a "no bot token configured"
error.

### Several workspaces

One worker can serve more than one Slack workspace. The top-level tokens stay
the default workspace, so an existing configuration is unchanged; `workspaces`
adds named ones, each with a `bot_token`, a `user_token` or both, and optionally
its own `api_base_url` (else the top-level one):

```yaml
bot_token: "${SLACK_BOT_TOKEN}"     # the default workspace
workspaces:
  partner:                          # ^[a-z0-9][a-z0-9_-]{0,63}$
    user_token: secret://PARTNER_SLACK_USER_TOKEN
  gov:
    bot_token: secret://GOV_SLACK_BOT_TOKEN
    api_base_url: https://slack-gov.com/api
```

Every Web API function (the typed ones, `slack::call`,
`slack::search::messages`, `slack::auth::test`, `slack::files::upload`,
`slack::files::download`) takes an optional `workspace`; `slack::notify` and
`slack::config-status` do not; absent, or `default`, means the default
workspace, and the argument is never sent to Slack. An unknown name fails with
the list of configured ones. To make one of the entries the default instead of
the top-level tokens, set `default_workspace: <name>` and leave the top-level
`bot_token` and `user_token` empty; `SLACK_BOT_TOKEN` and `SLACK_USER_TOKEN` in
the worker's environment are then not used for the top level. The bridge serves
the default workspace only, but a bridge turn can call functions for any
workspace (see "What a bridge turn can reach" below). `slack::config-status`
lists every workspace with the tokens it has and the identity of each.

### Tokens from the secrets worker

Every token field (`bot_token`, `user_token`, `app_token`, `signing_secret`,
and the tokens of each entry in `workspaces`) also accepts a reference the
[`secrets`](https://github.com/iii-hq/workers/tree/main/secrets) worker resolves:
`secret://NAME` (a value in its encrypted vault) or `env://NAME` (an environment
variable it reads, such as one in the project's `.env`). The configuration then
holds only the reference:

```yaml
bot_token: secret://SLACK_BOT_TOKEN
user_token: env://SLACK_USER_TOKEN
```

References need iii's `secrets` worker on the engine (literal tokens do not),
and the secret's `consumers` must list `slack`. The reference is resolved
through `secrets::resolve` each time the token is used (each Slack call, each
signature check, each Socket Mode connect), cached for up to five minutes, and
re-read at once when `secrets::on-changed` names it, so a rotated token is used
on the next call without a restart (a call whose lookup was already under way
when the change arrived still uses the value it fetched; it is not kept). An
open Socket Mode connection stays on the app token it was opened with until it
reconnects. While the secrets worker is unreachable, the last resolved value is
served for up to 30 minutes after it was last resolved (`signing_secret` not
beyond the five minutes: it fails closed), then calls fail. Any other error (the
secret missing, `slack` not a consumer, a vault or lookup failure) drops the
cached value at once. A reference that does not resolve fails the call with the
reason (reference missing, `slack` not a consumer, secrets worker not running)
and never falls back to another token; `slack::config-status` lists each one
under `secret_errors`. Other `scheme://` values are refused without echoing
them, and no token is ever logged or returned.

### Another Slack API root

`api_base_url` (default `https://slack.com/api`) is the root every Web API call
goes to. Set it to `https://slack-gov.com/api` for GovSlack. Nothing else is
accepted, at boot or on reload: tokens may come from the secrets worker, so
whoever can write the configuration must not be able to send a resolved token to
another host, a local service included. A loopback `http://127.0.0.1:<port>/api`
stand-in for tests is accepted only when the worker's process has
`SLACK_ALLOW_LOOPBACK_API=1` in its environment.

Identity (workspace, team id, bot user) is **not** configured — it is discovered
at boot via `auth.test` and reported by `slack::config-status`. All fields
hot-reload through the `configuration` worker; no restart.

Run `slack::config-status` to verify the tokens: it lists which token fields
are set (never their values) and the `auth.test` identity of the bot token and
of the user token.

### Enable the bridge

```yaml
signing_secret: "${SLACK_SIGNING_SECRET}"      # required for the bridge
public_base_url: "https://your-engine.example" # Slack posts events here
require_mention: true        # channels fire only on @bot mention (DMs always)
backfill_thread: true        # pull prior thread replies into the session on first mention
default_model: null          # optional; else the first model from router::models::list
functions_allow: ["slack::*"]
internal_only: false         # true: no guests, no shared channels (see below)
```

Point the Slack app's **Event Subscriptions** request URL at
`{public_base_url}/slack/events` and the **Interactivity** request URL at
`{public_base_url}/slack/interactions`. Subscribe to `app_mention`, `message.im`,
`message.channels`, and `assistant_thread_started`. Every inbound request is
HMAC-verified against `signing_secret`.

**When the bot acts:** in channels the bot acts only when explicitly @mentioned;
untagged messages are captured as thread context and folded into the next
mention. DMs always run a turn. Sessions are keyed per thread.

**What a bridge turn can reach:** the turn may call every function
`functions_allow` matches, by default `slack::*`, with any arguments. With a
`user_token` or extra `workspaces` configured, anyone who can mention the bot
can have the turn act with the user token or in another workspace, for example
to read the person's DMs. Narrowing `functions_allow` to fewer function ids
does NOT prevent this: every typed function accepts `use_user_token` and
`workspace`, and the credentials are the instance's, not the function's. To
isolate the bridge, run it from a separate instance of this worker on its own
engine or namespace (two `slack` workers on one namespace register the same
`slack::*` function ids, so a turn's call could reach the other one), with its
own `III_CONFIG_NAME`, whose configuration has only a bot token: no
`user_token`, no `workspaces`, and no `SLACK_USER_TOKEN` in its environment
(the env fallback would fill the blank `user_token`).

**Who can start one:** everybody who can write to the bot, guests and people of
other organizations in shared channels included. Set `internal_only: true` to
answer only full members of the workspace, outside shared channels. Do it before
you allow more than `slack::*`. A member can still bring outside text into a
turn, for example by asking about a page or a pull request.

**Files:** a picture sent with a message goes to the model as a picture, and a
small text file or a PDF as text (a PDF needs the `pdf` worker; of a scanned one
the model sees the first page). A picture over 1 MB or in a format models do
not take, such as a phone's HEIC, goes as Slack's preview of it. Of any other
file, and of those said earlier in the thread, the model gets the name and the
id, and opens it with `slack::files::read`.

**Examples to start from:** Slack shows up to four prompts at the top of the
bot's DM; a click sends one as the person's message. They are in the app's own
manifest, not in this worker:

```json
"features": { "agent_view": {
  "agent_description": "Calls your iii functions",
  "suggested_prompts": [{ "title": "What can you do?", "message": "What can you do here?" }]
} }
```

**Who uses it:** when a turn ends, its tokens and cost (sub-agents included) are
added to the person whose message started it. `slack::usage
{ days? }` returns them per person, the most expensive first. Whoever may have
the bot call it sees everybody's.

**Approving a call:** with the `approval-gate` worker connected, a call it holds
is a card in the thread: the function, its arguments word for word, and
**Approve**, **Reject** and **Always in this thread** (that function, in that
session). The card keeps the call and says who decided. A sub-agent's call is
asked for in the thread of the session it works for. Whoever may start a turn may
decide, so use `internal_only` with it. Everybody in the conversation reads the
arguments: approval-gate masks the fields it knows to be secret, not a password
written inside a command. What is held is approval-gate's configuration, not this
worker's.

**Stopping a turn:** a message that is only `stop`, `cancel`, `para`, `pare` or
`cancela` stops the turn that runs in its thread, in a channel without a mention
too. Written to the bot outside a thread, it stops what the person has running in
that conversation. While a turn runs, the thread shows
the step it is at and, past a minute, for how long.

## Asking a person first

A call names a channel as `C0123ABC` and a person as `U0456DEF`, which tells a
person little. So these functions have a describer, which says in one line what a
call would do, with names:

| Function | Its line, for example |
|---|---|
| `slack::chat::post-message` | `Slack: send a message to the channel "general", in the workspace "Acme", as "ada": "See you at eight"` |
| the same with `thread_ts` | `Slack: answer the message "Shall we meet?" by "Ben" in the channel "general", in the workspace "Acme", as "ada": "Yes"` |
| `slack::chat::post-ephemeral` | `Slack: send a message that only "Zoë" sees to the channel "general", …: "Psst"` |
| `slack::chat::schedule-message` | `Slack: send a message at 2026-12-27 09:00 UTC to the channel "general", which has no undo of its own, …: "Morning"` |
| `slack::chat::update` | `Slack: change the message "Shall we meet?" by "Ada" in the channel "general", …, to: "Let's meet"` |
| `slack::chat::delete` | `Slack: delete for good the message "Here it is" by "Ada" (holds 2 files, "contract.pdf" and 1 more) in the channel "general", …` |
| `slack::reactions::add` · `remove` | `Slack: put the reaction "tada" on the message "Shall we meet?" by "Ben" in the channel "general", …` |
| `slack::files::upload` | `Slack: upload the file "plan.pdf" (a PDF, 75.6 KB) to the channel "general", …, with the message: "The plan"` |
| `slack::conversations::invite` | `Slack: invite "Ben", "Zoë" to the private channel "launch", where they can read what was written before, …` |
| `slack::conversations::open` · `join` · `create` · `archive` | `Slack: create the private channel "launch", …` |
| `slack::conversations::set-topic` · `set-purpose` | `Slack: set the topic of the channel "general", which the channel sees as a message, …, in place of "Old": "New"` |

The describer of `slack::chat::post-message` is
`slack::chat::post-message::describe`, and so on. A function names it in its
metadata as `approval_describe`, and it is marked `read_only`. It takes
`{ arguments, within_ms? }`, the call as it is held and how long the caller goes
on waiting (300 when omitted, and at most), and answers
`{ summary, account?, refused? }`. An approval gate that reads `approval_describe`
shows the line. `approval-gate` does not yet:
there the person reads the arguments. For a line to be made, the describer itself
must not wait for an approval.

**What stands in the line.** The conversation and whoever gets it are never cut. A
workspace's name has room for 38 characters, whatever else the line holds;
`account` has it whole. The line names the person or the bot it goes out as; where
that has no room it says only "as its user" or "as its bot". It says when a
conversation is private or shared with another organisation, and when somebody is a
guest, a bot, deactivated or of another organisation.

Whom a text tells stands before it. `@channel`, `@here` and `@everyone` always do,
people and user groups as many as fit, and how many more. A long text is cut where
it can be seen, with its length and the words "open the whole call", and never inside
the host of an address, with or without its `https://`. A link stands whole or behind
the cut, and then the line says so: `a link to "example.com" follows`, by its real
address and not by its own words, or `3 links follow`. It says the same of a link at the
very start of which only the words can be read. Everything that is not this
worker's own is in quotes, and characters that nobody sees, or that turn
the direction, stand by their number, such as `\u{202e}`. A name that Slack doesn't
give in time is said to be missing, and the id stands in its place.

`blocks` and `attachments` are what Slack shows in place of the text, so the line
has the words in them. It also says another name for the sender (`username`), a
picture of its own, data for apps (`metadata`), and that an answer is shown
outside its thread (`reply_broadcast`). Slack's `as_user` is refused: by rules that
depend on the app it can send as somebody else than the line says.

**What else a line says, where it matters:**

- **Files and attachments** that lie in the message a call is about. The line says that
  they are in it, not what Slack does with a file when its message is deleted.
- **An edit:** which pictures, buttons and other blocks go, since Slack keeps none of them
  when a new text or new blocks are given: `its 2 pictures and 3 buttons go`. Whether
  attachments come off or stay, and when Slack puts no "(edited)" on the message, as with
  `blocks` or for one that an app wrote. When the message couldn't be read for the line
  and turns out to hold such blocks, the call fails with `changed`.
- **A file given as `content`:** its text as far as there is room, with its length, and in
  any case "open the whole call" when it isn't shown whole. When its name says something
  else than its contents, that stands there too, as for base64.
- **An invitation:** that somebody can read what was written before. It is left out only
  for full members in a public channel, who can do that already.
- **A file given as base64,** which nobody can read in the call: what it is by its first
  bytes, and in capitals when it is known to be something else than its name says, such
  as `NOT A PDF: A PROGRAM`. Where the bytes don't tell, that it wasn't recognised and
  that its contents can't be read. "with macros" where an archive names a part that
  Office keeps macros in; what lies compressed inside another archive isn't seen.
- **A `file` that was handed on:** the same, when it was attached, taken or downloaded,
  and of which page (see [Files that are handed on](#files-that-are-handed-on)).

**What the line refuses** is refused after a yes too, and nothing is sent. The line
and the error say what to do instead:

- A conversation that is not named by its id. To write to somebody directly, use the
  `D…` id of the direct conversation with them: `slack::conversations::list` with
  `types: "im"` has it beside their `user` id. A `U…` id is refused, since Slack
  decides by the token which conversation that is.
- A message without anything in it, more than 12 people at once (8 for one
  conversation), or a file that can't be read.
- An edit with `attachments` alone, since Slack puts them beside what is there.
- A line that is too long even at its shortest: by how much, and what to leave out.
- A parameter that this worker doesn't know, by its name, since nobody could say what
  it changes.
- `metadata` that is anything but an object with `event_type` and `event_payload`,
  since Slack may show the rest of it to everybody. A message for one person or a
  later time takes none: Slack ignores it there, or doesn't post the message.

The describer then also answers `refused`: one line of at most 256 characters for
whoever made the call, with why and what to do instead. A gate that reads it can
answer the call with that line, without asking a person. It is there only when no
answer of theirs could change anything, so not for a line that is too long while a name
or a message in it could not be read. `summary` says the same to the person.

**A call does what its line said, or nothing.** Before a described call is sent, the
worker asks Slack again. When the workspace or the account in it, the conversation's
name, who can read it, a named person, the message it is about, or the topic or
purpose it writes over is no longer what the line showed, or can't be read again,
the call fails with `changed` and nothing was sent. One line is good for one call:
the same message twice takes two. When there are several lines for the same call,
nobody can tell which one got the yes, so the call has to agree with all of them; if
one differs, all of them are used up.

**When Slack limits requests,** the worker waits up to 5 seconds and looks once more.
Otherwise the call fails with `limited` and how long to wait. Nothing was sent, and
the line is not used up. A message of more than 4,000 characters fails with
`outcome_unknown` then, since Slack may have posted a part of it.

**`--only-described`.** Without a line before it, a call runs as it always did.
Start the worker with this flag when a gate asks about every one of these functions:
then a call that was not described since the worker started, or whose line was used
already, fails with `not_described`. A line counts for a day, and only when it was
ready within 300 ms of being asked for (or within a smaller `within_ms`), since a
gate may not wait longer. A later line is never used, but the call has to agree with
it too. It is a flag and no setting, so that no change of the configuration lifts
it, and `slack::config-status` answers `only_described: true` while it is on. Other
workers that call these functions need a line then too.

**Only the approval gate's lines count.** The worker goes by the name that the engine
gives for the caller: `approval-gate`, or the one named at the start with
`--described-for <worker>`. Anybody else who has a call described reads the same line,
and nothing is remembered: it permits no call and stands in the way of none. When the
engine names nobody, the line doesn't count either. `slack::config-status` answers that
name as `described_for`, how many lines it has asked for since the worker started, also
those that came too late or refused the call (`lines_counted`), and since when it has
asked for none (`none_counted_since`). While that is none at all, the log names every
other caller once, up to ten: when one of them is your gate, start the worker with its
name.

**When Slack's answer is lost,** the error says `outcome_unknown`: it may have
happened. Nothing is sent again by itself. The error says where to look before the
call is made again, for this very function.

What remains:

- `--only-described` shows that a line was made, not that anybody read it or said
  yes. That is the gate's part.
- On a busy engine a line that was ready in time can still reach the gate too late.
  The person then decides without it, and the call counts as described all the same.
- Slack takes no "only if unchanged". Between the second look and the message there
  is a moment in which something can change.
- A scheduled message is compared for the last time when it is handed to Slack, not
  when it goes out, up to 120 days later. By then the channel may be public, or shared
  with another organisation. `slack::chat::list-scheduled` lists what was scheduled with
  the same token, by others who use it too; Slack's own app may not show it. No function
  of its own takes one back: `slack::call` can, with `chat.deleteScheduledMessage`, until
  60 seconds before its time.
- An upload is compared twice, the second time right before the step that shows the
  file. The kind of a file comes from a few of its bytes, and says nothing about what
  else is in it.
- Archiving can be undone in Slack, not with this worker.
- Two people can have the same name. The id is in the call beside the line.
- The names need the scopes that read them: `channels:read`, `groups:read`,
  `im:read`, `mpim:read` and `users:read`, and for a message the matching
  `…:history`. A name without its scope is said to be missing.
- An app that is given to other organisations may read one thread a minute, by
  Slack's limits. Answers and reactions then often fail with `limited`.

## Files that are handed on

An agent can't put a large file into a call, and nobody can read base64. So
`slack::files::upload` also takes a `file` by reference:

```json
{ "filename": "plan.pdf", "file": { "key": "chats/9c1d…/0b9f…", "sha256": "5e88…", "size": 482113 },
  "channel_id": "C0123ABC" }
```

[`outgoing::put`](https://github.com/JustYannicc/iii-workers/tree/main/workers/outgoing)
puts a file of the agent's own chat into a storage bucket and answers these fields.
Start the worker with `--files-from <bucket>` to take files from there. Without the
flag a `file` is refused. The bucket is in no call and no setting, so nothing outside
it can be named. Agents must not reach `storage::*` themselves.

- **What a person reads** comes from the file and its note, not from the call, for example
  `upload the file "plan.pdf" (a PDF, 482.1 KB, attached 2026-12-26 13:05 UTC)`, or
  `a picture of "example.com/pricing", 2026-12-26 13:05 UTC, not shown here`. The page's
  host is always whole, and a picture or a download without a page is refused. Where a
  line has no room, `that page` stands for a host and a time that the file's name says.
  Of a file over 1 MiB its two ends are read for that.
- **When nobody could look at the file in time,** the line says so, and a yes to it sends
  nothing: the call fails with `changed`, and the next line has the facts.
- **Before it is sent,** the call has to come from the chat the file is of, as the harness
  says. Then all of the file is read, at most 50 MB. Its size and SHA-256 have to be the
  call's, and its kind what the line said. Exactly these bytes are sent. When all of a
  large file is of another kind than its two ends, the call fails with `changed`, and
  the next line says what it is.
- **Once Slack has it,** the file is deleted from the bucket, so each send needs an
  `outgoing::put` of its own. After a failure it stays, and the same call can be made
  again.
- `unavailable` means that storage didn't answer: nothing was sent, and the line still
  counts.

Any worker can write to the bucket. Name, size and content are held by the call. The time
and the page are not, so a worker that rewrites a note changes what is said of them.

## Functions

Messaging — `slack::chat::post-message` · `update` · `delete` · `post-ephemeral`
· `schedule-message` · `list-scheduled` · `get-permalink`

Conversations — `slack::conversations::list` · `info` · `history` · `replies` ·
`create` · `invite` · `join` · `members` · `open` · `set-topic` · `set-purpose` ·
`archive`

Reactions — `slack::reactions::add` · `remove` · `get`

Files — `slack::files::upload` (`content`, `content_base64` or `file`; reserve URL →
upload bytes → finalize) · `info` · `list` · `download` · `read`

Users — `slack::users::list` · `conversations` · `info` · `lookup-by-email` ·
`profile-get`

`slack::users::conversations` lists the conversations a user is in (Slack's
`users.conversations`): the token's own user by default. Slack lists only
public channels unless `types` says otherwise, so to get the channels, DMs and
group DMs of the person who authorized the user token, call it with
`use_user_token: true` and `types: "public_channel,private_channel,im,mpim"`.

`slack::files::read { file, workspace?, offset? }` returns `{ content }`, blocks a
model can use: the text of a text file or a PDF, 60 KB at a time (`offset` goes
on), or a picture of at most 95 KB, else Slack's largest preview that fits.

`slack::files::download { file, workspace?, use_user_token?, max_bytes? }` returns
`{ name, mimetype, size, content_base64 }`. It reads the file's
`url_private_download` from `files.info` and fetches it with the token, which is
sent only to Slack's file host for the API root in use: `files.slack.com`, over
https, for `slack.com` (a loopback stand-in's own origin in tests). GovSlack's
file host is not documented, so downloads in a `slack-gov.com` workspace are
refused rather than sending the token to a guessed host. A file whose URL points
elsewhere (a remote file can point anywhere) is refused. Redirects are followed
by hand: within that origin with the token; to another https host of Slack's
(`slack.com`, `*.slack.com`, `*.slack-edge.com`) without the `Authorization`
header or any other credential, and the rest of the chain then stays without
it; anywhere else, or over http, not at all. Slack is reported to answer
downloads with a 302 to `files-origin.slack.com`, which this follows, while the
token never leaves the origin it was meant for. The redirect limit (5) and the
size limit hold across the whole chain. A file above `max_bytes` (default and ceiling:
the `max_download_bytes` setting, 10 MiB) is refused without reading past the
limit. `max_download_bytes` itself may be at most 32 MiB: the content comes back
base64-encoded (a third larger) in one engine message, which the SDK caps at
64 MiB. When Slack answers with its HTML sign-in page instead of the file (an
expired or revoked token, or one without `files:read`), the download fails with
that reason rather than returning the page; a real HTML file is returned. For an
uploaded file (`mode: hosted`, or no mode given), when `files.info` states its
`size` the body must be exactly that many bytes, whatever its type, or the
download fails ("the download is not the file", with both lengths). It is a
heuristic: it refuses a sign-in page served at the file's own path unless that
page happens to have the file's exact length. It is skipped without a stated
size, and for Slack's own kinds (snippets, posts, canvases), which may download
in another form than `size` counts; the byte cap still applies to them.

Views — `slack::views::open` · `publish` · `update` · `push`

Pins / bookmarks — `slack::pins::add` · `list` · `slack::bookmarks::add`

Search — `slack::search::messages` (requires `user_token`)

Assistant — `slack::assistant::set-status` · `set-title` · `set-suggested-prompts`

Admin — `slack::auth::test` (bot identity, or the user's with `use_user_token`) ·
`slack::config-status`

Escape hatch — `slack::call { method, params, as_user?, workspace? }` calls any Slack Web API
method by name, so every method is reachable even before it has a typed wrapper;
its `as_user` sends the user token.

Usage — `slack::usage { days? }` (see "Who uses it" above)

Bridge — `slack::notify { session_id, text|blocks }` reaches the Slack thread
bound to a session out-of-band (e.g. a scheduled reminder). `slack::events` and
`slack::interactions` are the HMAC-verified HTTP ingress endpoints; the
`slack::on-*` functions are observer targets that stream harness output and post
approvals.

The worker provides no observable event functions of its own.

## Observers

The bridge observes other workers' functions; each observer stays `pending`
until that worker registers the function.

| Observed function | Args / filters | Target | Target receives |
|---|---|---|---|
| `http::on-request` | args `{ method: "POST", path: "/slack/events" }` | `slack::events` | the HTTP request; streams the response |
| `http::on-request` | args `{ method: "POST", path: "/slack/interactions" }` | `slack::interactions` | the HTTP request; streams the response |
| `session::on-message-added` | filters `{ "input.message.role": { "$in": ["assistant"] } }` | `slack::on-message-added` | `MessageAddedEvent` (envelope `output`, `capture: [output]`) |
| `session::on-message-updated` | filters as above | `slack::on-message-updated` | `MessageUpdatedEvent` (envelope `output`, `capture: [output]`) |
| `harness::on-turn-started` | none | `slack::on-turn-started` | `TurnStartedEvent` (envelope `output`, `capture: [output]`) |
| `harness::on-turn-completed` | none | `slack::on-turn-completed` | `TurnCompletedEvent` (envelope `output`, `capture: [output]`) |
| `approval::on-pending-created` | none | `slack::on-pending-created` | `PendingApprovalRecord` (envelope `output`, `capture: [output]`) |
| `approval::on-pending-resolved` | none | `slack::on-pending-resolved` | `PendingResolvedEvent` (envelope `output`, `capture: [output]`) |
| `secrets::on-changed` | none | `slack::on-secret-change` | the secret change event; evicts the cached value of a `secret://` or `env://` token (envelope `output`, `capture: [output]`) |
| `configuration::on-updated` | filters `{ "input.id": { "$eq": "<config id>" }, "input.event_type": { "$eq": "configuration:updated" } }` | `slack::on-config-change` | the configuration event (envelope `output`, `capture: [output]`) |

The session, harness and approval observers exist from boot, so an
approval-gate that connects later is observed with no extra step; each
`approval::on-pending-created` event posts an inline approval into the
session's thread. The two route observers exist while the HTTP bridge is
enabled; a config reload that disables it disposes them. The route observer is, in code:

```rust
iii.observe(
    Source::function("http::on-request")
        .args(json!({ "method": "POST", "path": "/slack/events" })),
    "slack::events",
);
```

Typed functions accept the well-known parameters explicitly and pass any
additional Slack parameters through (Slack's own `as_user` included), plus
`use_user_token` and `workspace`, which choose the token and are not passed
through. Each returns the full Slack response payload.

## Local development

```bash
cargo run -- --url ws://127.0.0.1:49134 --config ./config.collect.yaml
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```
