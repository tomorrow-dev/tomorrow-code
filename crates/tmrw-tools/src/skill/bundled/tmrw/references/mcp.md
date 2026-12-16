# MCP

- `tmrw mcp add|add-json|list|get|remove|login|logout|debug` manage servers, in project or user scope;
  `tmrw mcp serve` exposes tmrw itself as a server.
- Tools of a server appear as `mcp__<server>__<tool>`, deferred until loaded with `ToolSearch`.
- A project server asks for approval once; `tmrw mcp reset-project-choices` forgets it.
- Channel servers (`channels.servers`) bring inbox decisions to chat apps and declare the
  `tomorrow/decision` extension (see `tomorrow-fields.md`).
- Prefer a CLI (`gh`, `gcloud`) to an equivalent MCP server when there is one.
