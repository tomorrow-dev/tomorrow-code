# The web client and the HTTP API

- `tmrw web` serves the web client; `tmrw web pair|devices|revoke` manage paired devices.
- `/api/v1` is the HTTP API of the daemon: sessions, messages, prompts, permissions, config,
  providers, MCP, files. Routes: `generated/api.md`. Authentication is a bearer token.
- `tmrw api openapi` prints the OpenAPI schema; `sdk/openapi.json` is its committed copy.
- Events stream from `/api/v1/events` (all sessions) and `/api/v1/sessions/{id}/events`.
- A change in the TUI ships its web counterpart in the same batch.
