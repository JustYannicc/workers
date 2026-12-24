# iii-chat-tools

An agent that iii starts (Claude Code, Codex, any ACP agent) gets iii's
functions as MCP tools tied to its chat
([contract](../../tech-specs/2026-12-chat-tools/README.md)). This crate is what
the workers that start such agents share:

- `offer` asks `mcp-server` for the endpoint, makes the chat's key and
  registers its SHA-256 with the harness. An error is one line for the log, and
  the agent then starts without the tools.
- `revoke` ends the chat's key.
- `ChatKey` shows itself only through `bearer()`. `redact` takes keys out of
  text that came from an agent.

How the agent gets the server, and what it is told about it, is each worker's own.
