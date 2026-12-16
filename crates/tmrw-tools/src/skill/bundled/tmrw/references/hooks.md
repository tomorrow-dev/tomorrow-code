# Hooks

Hooks follow the protocol of Claude Code and run with the rights of the user, outside the sandbox.

- Declare them under `hooks` in a settings file: event, then groups of `{matcher, hooks: [...]}`.
  A hook is a `command` (JSON on stdin), an `http` call or an `mcp_tool`.
- Exit 0: stdout is JSON or plain text; exit 2 blocks, stderr is the reason; any other code does not
  block unless `onFailure: "block"` on an event that reads it.
- The events, what each matcher compares and each output are in `docs/reference/hooks.md` of the
  repository; the one-line list of events is `generated/hooks.md`.
- A hook that formats or checks after an edit is `PostToolUse` with matcher `Edit|Write`.
- `/hooks` in a session lists what is loaded.
