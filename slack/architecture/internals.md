# slack — internals

## API surface

Each typed `slack::*` function serializes its request struct into Slack API
params and POSTs them to `{api_base_url}/<method>` (default
`https://slack.com/api`) with the bot token, or the user token for
`search.messages`, for a call with `use_user_token: true`, and for every call
when no bot token is configured, resolving a `secret://` token at that moment,
in the workspace the call names (default when absent). Slack's read methods
that accept nothing else go form-encoded (`requires_form_encoding` in
`clients/slack.rs`); the rest go as JSON. `use_user_token` and `workspace` are
stripped before the params go to Slack (`functions::Routed`,
`functions::InWorkspace`); Slack's own `as_user` parameter passes through. The
full Slack payload is returned wrapped in the
typed `SlackResponse { ok, ..data }`. `slack::call { method, params }` reaches any
method without a typed wrapper. A non-`ok` Slack response becomes a handler error.

## Calls a person is asked about

`said::register` registers a function together with its describer
(`<id>::describe`). `said/calls.rs` has the line of each request (`Asks`),
`said/line.rs` fits it into 256 characters, `said/words.rs` finds the words and
the mentions in a message, and `said/look.rs` asks Slack for the names.

- `describe` has 250 ms for Slack and starts from the names it saw before
  (`Names`): in earlier looks, and in what `conversations.list`,
  `conversations.info`, `users.conversations`, `users.list`, `users.info` and
  `users.lookupByEmail` answered to anybody. They are kept by token, so one account never
  gets a name that another one may see. An old name costs a refused call and never
  a wrong one. The look goes on after its time, for the next line.
- `said/handed.rs` reads a file that another worker handed on, from the bucket of
  `--files-from`: its note and enough of it for the line, all of it before the upload.
- `refused` in its answer is why the worker refuses the call whatever a person says. For
  a line that is too long it is there only when the look came to its end in time and
  nothing is missing (`Facts::is_all_of`).
- Only a line for the approval gate is kept (`Lines::counts`), by the engine's word for
  the caller.
- What a line said is kept in memory under a digest of the function and the arguments
  as they were given, with their fields in order, for a day and at most 2,000 lines;
  the text of a message only as a digest.
- `send` takes one line for the call, looks at Slack without the names from before,
  compares with every line that is open for it, and sends with the credentials it
  looked with. When one of them is a refusal, the call is refused and all of them are
  used up. When Slack takes no more requests, the line goes back.

## Inbound bridge

### Ingress (HTTP only)

The bridge serves two HTTP routes when `public_base_url` +
`signing_secret` are set:

- `slack/events` → `slack::events`
- `slack/interactions` → `slack::interactions`

Both are channel-based handlers: they read the **raw** request body from the
engine `request_body` read channel (`httpio::read_incoming`), verify the Slack v0
signature over those exact bytes (`signing::verify`, 5-minute replay window,
constant-time compare), then write the response on the paired write channel. The
raw body is required because the signature is computed over it; a re-serialized
parsed body would not match. Socket Mode is intentionally not used — the engine's
`http::on-request` routes are the public surface.

`slack::events` answers the `url_verification` challenge, acks `event_callback`
within Slack's 3-second window, and processes the event asynchronously.

### When a turn runs

`dispatch.rs` gates turns:

- `app_mention` (channel) or any `message.im` (DM) → run a turn.
- A channel `message` that does **not** mention the bot is captured into a
  per-thread pending buffer in `state` and never acted on alone.
- `event_id` dedupe guards Slack retries.

`turn.rs` builds the turn. On the first mention in a thread it backfills prior
replies (`conversations.replies`) plus the pending buffer into the session as
context, bounded by `backfill_max_messages`. Bot, app and integration messages are
not backfilled, an alert thread's bot-posted root included. The context rides
after the typed text in an `<attached-file path="slack-thread">` block, so
memory's learned-rule gate never counts thread lines as the user's words, the
asker's own earlier lines included. A `/compact` mention goes bare, with no
context, so the harness runs it as the command. The model comes from `default_model`
(validated against `router::models::list`) or the first available model — no
vendor names are baked in. The Slack channel-context prompt
(`prompts/channel-context.txt`) is layered onto the system prompt. The returned
`session_id` is mapped to the thread so streamed output knows where to go.

### Streaming back

`session::on-message-*` events for the bound session reach `stream.rs`, which opens
`chat.startStream` once, sends each text delta via `chat.appendStream`, and closes
with `chat.stopStream` on `harness::on-turn-completed` (with a `chat.update` fallback
for workspaces without AI-app streaming). The assistant-thread "thinking" status
is set best-effort via `assistant.threads.setStatus`.

### Approvals

When the optional `approval-gate` worker is present, `approval::on-pending-created`
posts a Block Kit message with Approve / Reject / Approve-always buttons; the
`block_actions` interaction resolves the held call via `approval::*` and clears
the buttons.
