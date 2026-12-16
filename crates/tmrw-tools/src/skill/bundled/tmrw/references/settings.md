# Settings

- Files: user `~/.config/tmrw/tmrw.jsonc`, project `.tmrw/tmrw.jsonc` (and `.tmrw/tmrw.local.jsonc`),
  objective `objectives.<id>` in the project file. More specific wins; tables merge, lists grow.
- `--config key=value` sets a key for one run; the managed `/etc/tmrw/tmrw.jsonc` wins over all.
- `tmrw config list|get|set` reads and writes. Every key, type and default: `generated/settings.md`.
- Claude Code files (`.claude/`, `~/.claude`) are read-only for tmrw; overrides go in `.tmrw/`.
- `skillOverrides` (Claude Code's setting, read by tmrw): per skill name, how it shows:
  `on`, `name-only`, `user-invocable-only` or `off`. Use it to hide a skill that costs context
  without being used (`/skill-doctor` says which).
- `disableBundledSkills` (or `CLAUDE_CODE_DISABLE_BUNDLED_SKILLS`) turns the bundled skills off.
