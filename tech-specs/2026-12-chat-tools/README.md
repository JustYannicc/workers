# iii's tools in every harness

Status: contract, draft 4. Nothing here is built yet.

An agent that iii starts (Claude Code, Codex, any ACP agent) gets iii's
functions as MCP tools, tied to its chat. Its calls pass the same function
policy and the same approval gate as the calls of iii's own agent.

## Rules

1. **A key opens the tools below and nothing else.** A call that reaches a
   function directly through a listener never meets the approval gate: the gate
   observes the harness's pre-call hook. So no key grants a function by its id.
2. **The key itself never crosses the engine.** Whoever makes it sends only its
   SHA-256. Payloads are kept in traces.
3. **The chat comes from the key,** never from an argument, `III_SESSION_ID` or
   a worker's name.
4. **A digest is not a key.** Digests cross the engine, so knowing one opens
   nothing.
5. **No answer is no permission.** Unknown key, no running turn, harness or gate
   not answering: refused.

## The key

- `iii_chat_` and 64 lowercase hex characters (32 random bytes).
- Made by the worker that starts the agent. It gives the key to the agent and
  its digest to the harness.
- One per chat. Registering another replaces it, and the old one is refused at
  once. A sub-agent's chat has a key of its own.
- It ends when it is replaced or revoked, when the chat is deleted, and when the
  chat moves to another harness.
- It only works while a turn of its chat runs. Between turns, a valid key gets
  `chat_key.no_turn`, which says so: a background job that outlives its turn
  should not look like a broken key.
- It proves which key was used, not who holds it. Agents that can read each
  other's files or processes can use each other's keys.

## Functions of the harness

All are internal and `observable: false`, and the harness records no input or
output of theirs in its own traces: `observable: false` alone does not keep the
SDK from copying both into a span. `digest` is the SHA-256 of the whole key, in
lowercase hex.

| Function | Input | Answer |
|---|---|---|
| `harness::chat-key::register` | `session_id`, `digest` | `{ ok }`. Only for the connection that registers `<namespace>::harness::turn` of that chat's harness, checked by the engine's caller id as in `harness::ask::relay` |
| `harness::chat-key::revoke` | `session_id` | `{ ok }`. The same caller |
| `harness::chat-key::check` | `digest` | `{ session_id, harness, turn_id }`, `turn_id` null between turns. An unknown, replaced or revoked digest is always the same `chat_key.refused` |
| `harness::tools::search` | proof, `query`, `limit?` | ids and descriptions this chat may call. An empty `query` answers the names of the MCP servers in `mcp-client` that this chat may use, for the endpoint's instructions |
| `harness::tools::describe` | proof, `function_ids` | their contracts |
| `harness::tools::call` | proof, `function_id`, `namespace?`, `arguments`, `description`, `call_id`, `wait_ms?` | see below |
| `harness::tools::result` | proof, `call_id`, `wait_ms?` | the same answer, for a call that was still waiting |

**The proof** is one of two. A call that has both is refused, and so is one that
has neither.

- **From a listener:** `caller.context` with `session_id` and `key`, which the
  engine fills in from the connection's own sign-in. `key` is the first 16 hex
  characters of the SHA-256 of the digest, taken as its 64 characters of text.
  The harness compares it with the chat's present key at every call, because a
  connection keeps its context for life and must not outlive a replaced key.
- **From `mcp-server`:** `key_digest` in the input. Accepted only from the
  connection that registered `mcp-server::chat::endpoint`, checked by the
  engine's caller id. A worker's name is not enough: on the engine's open port a
  worker chooses its own.

**A call** answers one of:

- `{ status: "done", content, is_error, details }`
- `{ status: "denied", reason }`
- `{ status: "waiting", call_id }`: a person has not decided yet, or the function
  is still running, after `wait_ms`. Ask `harness::tools::result`. Some clients
  give up on a tool after a minute, so a held call must not depend on one request.

A call that waited is checked against the chat's policy once more when it is
released: what was allowed when it was asked may be switched off by then.

The same `call_id` again never runs the function twice. A turn that ends or is
stopped withdraws its waiting calls.

A held call shows the card the chat shows for iii's own agent, and
`approval::resolve` settles it through `harness::function::resolve` as today. A
sub-agent never gets more than its parent.

## The MCP endpoint

`mcp-server` serves chats on a loopback listener of its own, not through the
`http` worker, whose traces would hold the key. It is the only worker that sees
a key, and it records no payloads.

- `mcp-server::chat::endpoint {}` answers `{ url }`. Not registered, or an error:
  start the agent without the tools, as before.
- It turns iii's content blocks into MCP's. Images differ: iii says `mime`, MCP
  `mimeType`.
- The client sends `Authorization: Bearer <key>` on every request. Every request
  is checked again, so a revoked key stops at once.

## What a harness adapter does

1. Ask `mcp-server::chat::endpoint`.
2. Make a key, register its digest, and wait for the answer.
3. Give the agent the MCP server `iii-chat`, type `http`, with that URL and the
   `Authorization` header. Never on a command line: other users can read those.
   An agent that takes no HTTP servers starts without it. The name is not `iii`,
   because iii's own README tells people to add a server with that name, and then
   the agent would use theirs, without the chat's key.
4. Keep the key only in memory or in a file only its user can read. An agent that
   outlives the adapter keeps its key.
5. Revoke it when the agent's session ends for good.

## The listener for a shell

Optional, for `iii call` and the SDKs in the agent's shell. It needs an engine
that passes `caller_context` on.

- `III_TOKEN` is the key and `III_URL` the listener. Both send it by themselves.
- The auth function answers `allowed_functions` with the four
  `harness::tools::*` ids, `allow_function_registration: false`, and
  `caller_context: { "session_id": "<chat>", "key": "<as above>" }`. No fixed
  `function_registration_prefix`: simultaneous `iii call` would collide. No
  middleware: the function would see the middleware as its caller.
- An auth function of one's own hashes the bearer and asks
  `harness::chat-key::check`. The prefix `iii_chat_` tells a chat's key from
  other keys.

### iii's own agent (later step, not to be built yet)

iii's own agent has a shell too, in `ide`. A key for its chats is made by the
worker that runs the shell, so that it never crosses the engine.

- **A chat has one shell namespace, kept by the harness:** the namespace whose
  `shell::exec` serves it. Only the deployment's settings decide it, never an
  agent or a function's argument.
- **`register` takes the connection that registers `shell::exec` in exactly that
  namespace,** for chats of the harness `iii` only. The function's name alone is
  not enough: an engine may have two shells, one behind a wall and one not.
- **Without a shell namespace a chat gets no key.** That is every chat today, so
  a shell outside a wall makes none.
- **Such a chat's shell and file calls run in that namespace only.** Today an
  agent may name another namespace in a call; for these chats that is refused,
  before the approval gate is asked.

This is a wall only where the agent cannot reach the engine's open port. Without
that, an agent with a shell can go around it, and no text may claim otherwise.
