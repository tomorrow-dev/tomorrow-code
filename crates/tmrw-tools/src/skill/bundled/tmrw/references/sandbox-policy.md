# Sandbox, permissions, policy

- Permission modes: `default`, `acceptEdits`, `plan`, `auto`, `bypassPermissions`; set by `--permission-mode`,
  `default_permissions` or the autonomy level. `permissions` holds allow, ask and deny rules.
- `tmrw sandbox` runs a command in the sandbox (filesystem and network limits) the session's `Bash` uses.
- The guard (`guardProfile`) judges risky commands; the judge of grey zones asks a small model.
- `tmrw policy check` tells what a rule set would do with a given action.
- `tmrw auto-mode defaults|reset` shows and resets the rules of auto mode.
- Never write in `.claude/`, `CLAUDE.md` or `~/.codex`: they are read-only for tmrw.
