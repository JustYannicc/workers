# iii-chat-tools

An agent that iii starts (Claude Code, Codex, any ACP agent) gets iii's
functions as MCP tools tied to its chat
([contract](../../tech-specs/2026-12-chat-tools/README.md)). This crate is what
the workers that start such agents share.

- `door::Door` listens on 127.0.0.1. `Door::place` makes one address for a chat,
  and the agent gets that address and no key.
- For each connection the door asks the system which process has the other end
  ([`iii-connection-owner`](../connection-owner/)). The worker says which
  processes are the chat's agent, asked anew each time. Any other one gets 403.
- The first request makes the chat's key and registers its SHA-256 with the
  harness. The key stays in memory, and the door adds it to each request it
  passes on to `mcp-server`.
- `Place::begin` opens the address for a turn. `Place::end`, at a stop, uses the
  key up. A dropped `Place` is gone.
- Only messages of MCP pass. For an agent that marks the tool calls of its
  model, `place` takes that mark, and a call without it is refused. This is a
  sign and no proof: the approval gate decides about each call.
- `Listen` is where the listener comes from: a socket the worker was started with
  (`III_CHAT_TOOLS_LISTEN_FD`), else a port of its own, which can be remembered in
  a file.
- It works on Linux. `door::supported()` has the sentence for the log elsewhere.

How the agent gets the address, and what it is told about the tools, is each
worker's own.
